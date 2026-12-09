//! The state of all overlay cards together and the text they show.
//!
//! [`OverlayModel`] owns what ui/overlay-cards.js keeps in module variables:
//! the control state, one record per card, the loading-screen, relic and
//! jungle states and the polled-keys signature. Storage-backed values are read
//! from the preference store on demand; the model never writes. A component
//! asks it for views, forwards events into it and runs the commands and
//! writes the model asks for.
//!
//! [`OverlayModel::texts`] is the text content of every settings card, in DOM
//! order, for the search of the settings page. It must say what the cards
//! render; the golden `texts/*` cases of the oracle pin it against the real
//! page in every language.

use crate::i18n::{t, Lang};
use crate::overlay::loadscreen::Calibration;
use crate::prefs::keys as K;
use crate::prefs::PrefStore;

use super::card::{status_text, CardRecord, CardView, External};
use super::control::{ActionKind, ControlModel};
use super::hold::{
    build_hotkeys, hold_count, hold_rows, monitored_keys, select_value, HoldDoc, MonitorSync,
};
use super::illustration::{illustration, Content, Shape};
use super::jungle::{
    CalContext, Controller, Inputs, JungleSettings, LiveContext, Proposal, SettingsView,
};
use super::loadscreen::{self, LoadscreenModel};
use super::preflight::{preflight, Preflight};
use super::preview::{Page, PreviewState};
use super::registry::{
    build_keys, key_label_key, mode_label_key, CardDef, Source, CARDS, FULLSCREEN, HOLD_KEYS,
    HOLD_MODES, PREFIX,
};
use super::relic::RelicState;

/// What the model reads from the page around it when it computes a view.
pub struct ViewCtx<'a> {
    pub lang: Lang,
    pub now_ms: f64,
    /// A game runs (the `live` event says so).
    pub in_game: bool,
    /// The backend reported an exclusive-fullscreen conflict.
    pub fullscreen_hint: bool,
    /// The calibration facts of the running game's HUD.
    pub live: Option<&'a LiveContext>,
    /// Speech output exists in this window.
    pub speech: bool,
    /// The status line of the game-config card, which the fullscreen card
    /// mirrors.
    pub config_status: &'a str,
}

#[derive(Debug, Default)]
pub struct OverlayModel {
    pub control: ControlModel,
    pub records: [CardRecord; 11],
    pub loadscreen: LoadscreenModel,
    pub relic: RelicState,
    pub jungle: Controller,
    pub settings: JungleSettings,
    pub monitor: MonitorSync,
    /// The key of the line under the hotkey selects, `None` while it is empty.
    pub hotkey_status: Option<&'static str>,
    /// The inline preview and the hotkey diagram.
    pub preview: PreviewState,
    augment: AugmentSync,
}

/// The one-time handover of the augment switch to the capture backend at the
/// binding, and the watch a switch write keeps on its storage key.
#[derive(Clone, Copy, Debug, Default)]
struct AugmentSync {
    synced: bool,
    running: bool,
    /// A write is waiting for the backend to confirm; any storage change of
    /// the key meanwhile is somebody else's confirmation.
    watching: bool,
    superseded: bool,
}

/// The index of the jungler card in [`CARDS`].
pub const JUNGLER: usize = 7;
/// The index of the loading-screen card in [`CARDS`].
pub const LOADSCREEN: usize = 6;
/// The index of the heal-relic card in [`CARDS`].
pub const ARAM_HEAL: usize = 9;
/// The index of the item-progress card in [`CARDS`].
pub const ITEMS: usize = 0;
/// The index of the augment card in [`CARDS`].
pub const AUGMENTS: usize = 5;

/// What a storage change asks of the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StorageEffects {
    /// The hold or hotkey values changed: the polled keys may have too.
    pub poll_keys: bool,
}

impl OverlayModel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_bound(&self) -> bool {
        self.control.is_bound()
    }

    /// The value a card's owner reports now, `None` while unknown.
    pub fn read(&self, index: usize, store: &PrefStore) -> Option<bool> {
        match CARDS[index].source {
            Source::Storage { key, default_on } => {
                Some(super::registry::read_switch(store.get(key), default_on))
            }
            Source::Loadscreen => self.loadscreen.enabled,
            Source::Jungler => self.jungle.enabled(),
            Source::Relic => self.relic.enabled(),
        }
    }

    /// `bind()`: every card reads its owner, the master state starts to be
    /// followed, the binder of the jungle settings renders once.
    pub fn bind(&mut self, store: &PrefStore, ctx: &ViewCtx) {
        for index in 0..CARDS.len() {
            let read = self.read(index, store);
            self.records[index].refresh(read, false, false);
        }
        self.control.bind();
        self.render_settings(ctx);
        self.render_preview(store);
    }

    /// A card's value changed in its owner (a storage change, the tracker, the
    /// relic snapshot): the card takes it as a confirmed update.
    pub fn confirmed_update(&mut self, index: usize, store: &PrefStore) {
        let read = self.read(index, store);
        let pending = index == JUNGLER && self.jungle.is_pending();
        self.records[index].refresh(read, true, pending);
    }

    /// `AppStorage` changed `key`. Storage-backed cards refresh; a change of
    /// the display values re-renders the inline preview, which is what resets
    /// the hotkey line to "no target" (there is no build target here).
    pub fn storage_changed(&mut self, key: &str, store: &PrefStore) -> StorageEffects {
        for (index, card) in CARDS.iter().enumerate() {
            if matches!(card.source, Source::Storage { key: owned, .. } if owned == key) {
                self.confirmed_update(index, store);
            }
        }
        if key == K::MAYHEM_TIER_V1 && self.augment.watching {
            self.augment.superseded = true;
        }
        if [
            K::OVERLAY_OPACITY_V1,
            K::OVERLAY_ITEM_MODE_V1,
            K::OVERLAY_HOLD_V1,
        ]
        .contains(&key)
        {
            self.render_preview(store);
        }
        StorageEffects {
            poll_keys: key == K::OVERLAY_HOLD_V1 || key == K::BUILD_HOTKEYS_V1,
        }
    }

    /// `renderOverlayInlinePreview()`. Without an open build target it also
    /// says so under the hotkey selects.
    pub fn render_preview(&mut self, store: &PrefStore) {
        self.preview.render_inline(store);
        self.note_cycle_state();
    }

    /// What the page knows about the running state changed; nothing is drawn
    /// before the pass the old page ran at that moment.
    pub fn set_preview_page(&mut self, page: Page) {
        self.preview.set_page(page);
    }

    /// `updateGoldTarget(gold)`: the diagram and the preview follow the real
    /// build target.
    pub fn gold_target(&mut self, gold: f64, store: &PrefStore) {
        self.preview.gold_target(gold, store);
        self.note_cycle_state();
    }

    /// A diagram button: the preview-only target moves one step. Without an
    /// open target the buttons switch off.
    pub fn cycle_preview(&mut self, direction: i64, store: &PrefStore) {
        self.preview.cycle(direction, store);
        self.note_cycle_state();
    }

    fn note_cycle_state(&mut self) {
        if !self.preview.frame().can_cycle {
            self.hotkey_status = Some("settings.hotkeys.noTarget");
        }
    }

    /// The jungle controller notified its listeners: the card takes the
    /// confirmed value and the settings binder renders.
    pub fn jungle_emitted(&mut self, store: &PrefStore, ctx: &ViewCtx) {
        self.confirmed_update(JUNGLER, store);
        self.render_settings(ctx);
    }

    /// The first step of the augment handover; `false` when it is done or
    /// runs.
    pub fn begin_augment_sync(&mut self) -> bool {
        if self.augment.synced || self.augment.running {
            return false;
        }
        self.augment.running = true;
        true
    }

    /// The startup handover is on its way; a switch write waits for it.
    pub fn augment_sync_running(&self) -> bool {
        self.augment.running
    }

    /// The handover finished. A failure marks the card.
    pub fn finish_augment_sync(&mut self, ok: bool) {
        self.augment.running = false;
        if ok {
            self.augment.synced = true;
        } else {
            self.records[AUGMENTS].error = true;
        }
    }

    /// An augment write starts waiting for the backend: storage changes of the
    /// key from now on count as other confirmations.
    pub fn watch_augment(&mut self) {
        self.augment.watching = true;
        self.augment.superseded = false;
    }

    /// Ends the watch and says whether somebody else confirmed the key.
    pub fn unwatch_augment(&mut self) -> bool {
        self.augment.watching = false;
        std::mem::take(&mut self.augment.superseded)
    }

    /// A `relic-timers` event, the getter's reply or a setter's reply. Taken
    /// snapshots refresh the card as a confirmed update.
    pub fn relic_snapshot(&mut self, snapshot: &serde_json::Value, store: &PrefStore) -> bool {
        let taken = self.relic.accept(snapshot);
        if taken {
            self.confirmed_update(ARAM_HEAL, store);
        }
        taken
    }

    /// The jungle settings binder's inputs.
    fn inputs<'a>(&'a self, ctx: &'a ViewCtx) -> Inputs<'a> {
        Inputs {
            controller: &self.jungle,
            in_game: ctx.in_game,
            can_open: self.control.can_change(ActionKind::Move, ctx.in_game),
            live: ctx.live,
            speech: ctx.speech,
            now_ms: ctx.now_ms,
            lang: ctx.lang,
        }
    }

    /// `render()` of the jungle settings binder.
    pub fn render_settings(&mut self, ctx: &ViewCtx) -> SettingsView {
        let inputs = Inputs {
            controller: &self.jungle,
            in_game: ctx.in_game,
            can_open: self.control.can_change(ActionKind::Move, ctx.in_game),
            live: ctx.live,
            speech: ctx.speech,
            now_ms: ctx.now_ms,
            lang: ctx.lang,
        };
        self.settings.render(&inputs)
    }

    /// The binder's current view.
    pub fn settings_view(&self, ctx: &ViewCtx) -> SettingsView {
        self.settings.view(&self.inputs(ctx))
    }

    /// The detect button: the context the detection runs in, or `None` when
    /// the click does nothing.
    pub fn begin_detect(&mut self, ctx: &ViewCtx) -> Option<CalContext> {
        let can_open = self.control.can_change(ActionKind::Move, ctx.in_game);
        let inputs = Inputs {
            controller: &self.jungle,
            in_game: ctx.in_game,
            can_open,
            live: ctx.live,
            speech: ctx.speech,
            now_ms: ctx.now_ms,
            lang: ctx.lang,
        };
        self.settings.begin_detect(&inputs)
    }

    /// The reply to the detection.
    pub fn finish_detect(
        &mut self,
        ctx: &ViewCtx,
        context: &CalContext,
        reply: Result<&serde_json::Value, String>,
    ) {
        let can_open = self.control.can_change(ActionKind::Move, ctx.in_game);
        let inputs = Inputs {
            controller: &self.jungle,
            in_game: ctx.in_game,
            can_open,
            live: ctx.live,
            speech: ctx.speech,
            now_ms: ctx.now_ms,
            lang: ctx.lang,
        };
        self.settings.finish_detect(&inputs, context, reply);
    }

    /// The confirm button: the proposal to write, or `None`.
    pub fn begin_confirm(&mut self, ctx: &ViewCtx) -> Option<Proposal> {
        let can_open = self.control.can_change(ActionKind::Move, ctx.in_game);
        let inputs = Inputs {
            controller: &self.jungle,
            in_game: ctx.in_game,
            can_open,
            live: ctx.live,
            speech: ctx.speech,
            now_ms: ctx.now_ms,
            lang: ctx.lang,
        };
        self.settings.begin_confirm(&inputs)
    }

    /// The enabled-module count of the checklist: a card in the middle of a
    /// write or with a pending failure counts as it last confirmed, the rest
    /// as their owner says now; an unknown card is not counted.
    pub fn modules_on(&self, store: &PrefStore) -> usize {
        CARDS
            .iter()
            .enumerate()
            .filter(|(index, _)| {
                let record = &self.records[*index];
                let value = if record.busy || record.error {
                    record.confirmed
                } else {
                    self.read(*index, store)
                };
                value == Some(true)
            })
            .count()
    }

    pub fn preflight(&self, store: &PrefStore, fullscreen_hint: bool) -> Preflight {
        let (doc, _) = HoldDoc::read(store.get(K::OVERLAY_HOLD_V1));
        preflight(
            self.modules_on(store),
            hold_count(&doc),
            fullscreen_hint,
            self.control.control.is_enabled(),
        )
    }

    /// The keys the backend polls: the held keys of the panels and the two
    /// hotkeys.
    pub fn polled_keys(store: &PrefStore) -> Vec<String> {
        let (doc, _) = HoldDoc::read(store.get(K::OVERLAY_HOLD_V1));
        monitored_keys(&doc, &build_hotkeys(store.get(K::BUILD_HOTKEYS_V1)))
    }

    /// `pushMonitoredKeys`: the list to hand to the backend, or `None` when it
    /// did not change.
    pub fn push_polled_keys(&mut self, store: &PrefStore) -> Option<Vec<String>> {
        self.monitor.update(&Self::polled_keys(store))
    }

    /// The card's paint state. The jungler's switch is owned by the tracker
    /// controller, which decides busy and failed.
    pub fn card_view(&self, index: usize) -> CardView {
        let external = (index == JUNGLER && self.is_bound()).then(|| External {
            pending: self.jungle.is_pending(),
            failed: self.jungle.config_error().is_some() || self.jungle.error().is_some(),
        });
        self.records[index].view(external)
    }

    /// A write of a detail control (hold row, item mode, loading-screen field)
    /// finished. A card's detail marks that card; the opacity slider has no
    /// card and marks the global line.
    pub fn details_persisted(&mut self, card: Option<usize>, ok: bool, store: &PrefStore) {
        match card {
            Some(index) => {
                self.records[index].error = !ok;
                let read = self.read(index, store);
                self.records[index].refresh(read, false, false);
            }
            None => self.control.set_global_error(!ok),
        }
    }

    // ---- text -----------------------------------------------------------------------------------

    /// The text content of the thirteen settings cards in DOM order: the
    /// global section, the eleven cards and the fullscreen card.
    pub fn texts(&self, store: &PrefStore, ctx: &ViewCtx) -> Vec<String> {
        let mut out = vec![self.globals_text(store, ctx)];
        for (index, card) in CARDS.iter().enumerate() {
            out.push(self.card_text(index, card, store, ctx));
        }
        out.push(fullscreen_text(ctx));
        out
    }

    fn globals_text(&self, store: &PrefStore, ctx: &ViewCtx) -> String {
        let lang = ctx.lang;
        let view = self.control.view(ctx.in_game);
        let mut text = String::new();
        let mut put = |value: &str| text.push_str(value);
        put(&t("settings.preflight", lang));
        put(&t("settings.overlay.master", lang));
        put(&t("settings.overlay.masterHint", lang));
        put(&t(view.status_key, lang));
        if self.is_bound() {
            let flight = self.preflight(store, ctx.fullscreen_hint);
            put(&t(flight.modules.chip_key(), lang));
            put(&flight.modules.text(lang));
            put(&t(flight.hold.chip_key(), lang));
            put(&flight.hold.text(lang));
            put(&t("settings.preflight.change", lang));
            put(&t(flight.fullscreen.chip_key(), lang));
            put(&flight.fullscreen.text(lang));
            put(&t(flight.result_key(), lang));
        } else {
            put(&t("settings.preflight.change", lang));
        }
        put(&t(view.move_key, lang));
        put(&t(view.preview_key, lang));
        put(&t("settings.opacity", lang));
        put(" (");
        put(&opacity(store));
        put("%)");
        put(&t("settings.hotkeys.heading", lang));
        put(&t("settings.hotkeys.hint", lang));
        put(&t("settings.hotkeys.previous", lang));
        put(&build_key_labels(lang));
        put(&t("settings.hotkeys.next", lang));
        put(&build_key_labels(lang));
        if let Some(key) = self.hotkey_status {
            put(&t(key, lang));
        }
        let diagram = self.preview.diagram().paint(lang);
        put(&t("settings.overlay.diagram.previous", lang));
        if diagram.chain_default {
            put(&t("settings.overlay.diagram.chain", lang));
        }
        for chip in &diagram.chips {
            put(&chip.name);
        }
        put(&t("settings.overlay.diagram.next", lang));
        put(&diagram.example);
        text
    }

    fn card_text(&self, index: usize, card: &CardDef, store: &PrefStore, ctx: &ViewCtx) -> String {
        let lang = ctx.lang;
        let view = self.card_view(index);
        let mut text = String::new();
        text.push_str(&svg_text(card.kind, lang));
        text.push_str(&t("settings.preview.illustrative", lang));
        text.push_str(" — ");
        text.push_str(&t(card.caption_key, lang));
        text.push_str(&t(card.title_key, lang));
        text.push_str(&t(card.description_key, lang));
        text.push_str(&t(card.switch_key, lang));
        text.push_str(&status_text(&view, lang));
        text.push_str(&t(&format!("{PREFIX}customize"), lang));
        let jungle_view = (index == JUNGLER && self.is_bound()).then(|| self.settings_view(ctx));
        if card.external {
            text.push_str(&t("jungle.enableHint", lang));
            if let Some(view) = &jungle_view {
                text.push_str(&view.status);
            }
        }
        if let Some(hint) = card.hint {
            text.push_str(&t(hint.key, lang));
        }
        text.push_str(&self.details_text(card, store, ctx, jungle_view.as_ref()));
        text
    }

    fn details_text(
        &self,
        card: &CardDef,
        store: &PrefStore,
        ctx: &ViewCtx,
        jungle_view: Option<&SettingsView>,
    ) -> String {
        let lang = ctx.lang;
        let mut text = String::new();
        let hold_row = |panel: &str, key_only: bool| -> String {
            let row = super::registry::HOLD_ROWS
                .iter()
                .find(|row| row.panel == panel)
                .expect("a hold row");
            // A key-only row has no mode to explain; its note says what the key does.
            let note = if key_only {
                "overlay.hold.heading"
            } else {
                "overlay.hold.desc"
            };
            let mut out = t(note, lang).into_owned();
            out.push_str(&t(row.title_key, lang));
            if !key_only {
                for mode in HOLD_MODES {
                    out.push_str(&t(mode_label_key(mode).expect("a mode label"), lang));
                }
            }
            for key in HOLD_KEYS {
                out.push_str(&key_label(key, lang));
            }
            out
        };
        match card.id {
            "items" => {
                text.push_str(&t("settings.itemDisplay", lang));
                text.push_str(&t("settings.itemName", lang));
                text.push_str(&t("settings.itemIcon", lang));
                // The preview box stays empty until the cards are bound.
                if self.is_bound() {
                    text.push_str(&self.preview.frame().paint(lang).text());
                }
                text.push_str(&hold_row("panel", false));
            }
            "skills" => text.push_str(&hold_row("skills", false)),
            "itemdiff" => text.push_str(&hold_row("itemdiff", true)),
            "timers" => {
                text.push_str(&t("minimap.open", lang));
                text.push_str(&hold_row("timers", false));
            }
            "inhibitors" => {
                text.push_str(&t("overlay.inhibitors.limitations", lang));
                text.push_str(&hold_row("inhibitors", false));
            }
            "augments" => {}
            "loadscreen" => {
                text.push_str(&t("settings.loadscreenHint", lang));
                for field in ["rank", "champwr", "form", "kda", "role"] {
                    text.push_str(&t(&format!("settings.ls.{field}"), lang));
                }
                text.push_str(&t("settings.loadscreenLiveDesc", lang));
                text.push_str(&t("settings.loadscreenLiveHint", lang));
                text.push_str(&t("settings.loadscreenLiveOnlyDesc", lang));
                text.push_str(&t("settings.loadscreenLiveOnlyHint", lang));
                text.push_str(&t("calibration.title", lang));
                text.push_str(&t("calibration.hint", lang));
                text.push_str(&t("calibration.enable", lang));
                let c: Calibration = loadscreen::read(store.get(K::LOADING_CALIBRATION_V1));
                text.push_str(&t("calibration.scale", lang));
                text.push_str(&loadscreen::output_text(c.scale));
                text.push_str(&t("calibration.x", lang));
                text.push_str(&loadscreen::output_text(c.x));
                text.push_str(&t("calibration.y", lang));
                text.push_str(&loadscreen::output_text(c.y));
                text.push_str(&t("calibration.preview", lang));
                text.push_str(&t("calibration.reset", lang));
            }
            "jungler" => {
                text.push_str(&t("jungle.heatmap", lang));
                text.push_str(&t("jungle.heatmapHint", lang));
                text.push_str(&t("jungle.callouts", lang));
                text.push_str(&t("jungle.calloutsHint", lang));
                text.push_str(jungle_view.map_or("", |view| view.callouts_status.as_str()));
                text.push_str(&t("jungle.lostAfter", lang));
                text.push_str(
                    jungle_view
                        .and_then(|view| view.lost_text.as_deref())
                        .unwrap_or("15"),
                );
                text.push_str(" s");
                text.push_str(&t("jungle.lostAfterHint", lang));
                text.push_str(&t("jungle.activeUntil", lang));
                text.push_str(&t("jungle.wholeGame", lang));
                for minute in crate::overlay::jungler::active_until_options(
                    self.jungle
                        .effective_config()
                        .and_then(|config| config.active_until_minute),
                ) {
                    text.push_str(&minute.to_string());
                }
                text.push_str(&t("jungle.calibration.title", lang));
                text.push_str(&t("jungle.calibration.hint", lang));
                text.push_str(&t("jungle.calibration.open", lang));
                text.push_str(&t("jungle.detect.button", lang));
                text.push_str(jungle_view.map_or("", |view| view.calibration_status.as_str()));
                text.push_str(jungle_view.map_or("", |view| view.proposal_text.as_str()));
                text.push_str(&t("jungle.detect.confirm", lang));
                text.push_str(&t("jungle.detect.discard", lang));
                text.push_str(&hold_row("jungler", false));
            }
            "wards" => {
                text.push_str(&t("overlay.wards.hint", lang));
                text.push_str(&t("overlay.wards.limitations", lang));
                text.push_str(&hold_row("wards", false));
            }
            "aram-heal" => {
                text.push_str(&t("relic.assumption", lang));
                text.push_str(&t("relic.holdHint", lang));
                text.push_str(&t("relic.calibrate", lang));
                if self.is_bound() {
                    text.push_str(&self.relic.status_text(lang, ctx.now_ms));
                }
            }
            "jungle-route" => text.push_str(&hold_row("jungle-route", false)),
            other => unreachable!("every card has details: {other}"),
        }
        text
    }
}

/// A text of the overlay settings: the supplemental table first, then the
/// shared dictionary.
pub fn label(key: &str, lang: Lang) -> std::borrow::Cow<'static, str> {
    crate::settings_model::extra_text(key, lang)
        .unwrap_or_else(|| std::borrow::Cow::Owned(t(key, lang).into_owned()))
}

/// The opacity label: the stored value, 55 while unset or empty.
pub fn opacity(store: &PrefStore) -> String {
    store
        .get(K::OVERLAY_OPACITY_V1)
        .filter(|value| !value.is_empty())
        .unwrap_or("55")
        .to_owned()
}

/// `LolData.overlayBgColor`: the sample's background. The terminal design is
/// fixed and its `--bg2` is black, so the colour is black at the opacity.
pub fn overlay_bg_color(percent: f64) -> String {
    format!("rgba(0, 0, 0, {})", loadscreen::js_number(percent / 100.0))
}

/// The opacity as the preview reads it: `Number(value) || 55`.
pub fn opacity_percent(store: &PrefStore) -> f64 {
    store
        .get(K::OVERLAY_OPACITY_V1)
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|value| *value != 0.0 && value.is_finite())
        .unwrap_or(55.0)
}

/// The label of a key option.
pub fn key_label(value: &str, lang: Lang) -> String {
    match key_label_key(value) {
        Some(key) => t(key, lang).into_owned(),
        None => value.to_owned(),
    }
}

fn build_key_labels(lang: Lang) -> String {
    build_keys()
        .iter()
        .map(|value| key_label(value, lang))
        .collect()
}

/// The text of an illustration's SVG.
pub fn svg_text(kind: super::illustration::Kind, lang: Lang) -> String {
    illustration(kind)
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Text {
                content: Content::Literal(text),
                ..
            } => Some((*text).to_owned()),
            Shape::Text {
                content: Content::Key(key),
                ..
            } => Some(t(key, lang).into_owned()),
            _ => None,
        })
        .collect()
}

fn fullscreen_text(ctx: &ViewCtx) -> String {
    let lang = ctx.lang;
    let mut text = svg_text(super::illustration::Kind::Fullscreen, lang);
    text.push_str(&t("settings.preview.illustrative", lang));
    text.push_str(" — ");
    text.push_str(&t("fullscreen.preview", lang));
    text.push_str(&t(FULLSCREEN.title_key, lang));
    text.push_str(&t("fullscreen.description", lang));
    text.push_str(&t("fullscreen.limit", lang));
    text.push_str(&t("fullscreen.restart", lang));
    for proxy in FULLSCREEN.proxies {
        text.push_str(&t(proxy.key, lang));
    }
    text.push_str(ctx.config_status);
    text
}

/// The select value a hotkey select shows for a stored key.
pub fn hotkey_selects(store: &PrefStore) -> (String, String) {
    let (previous, next) = build_hotkeys(store.get(K::BUILD_HOTKEYS_V1));
    (select_value(&previous), select_value(&next))
}

/// The hold rows for the stored document.
pub fn rows(store: &PrefStore) -> Vec<super::hold::HoldRowState> {
    hold_rows(&HoldDoc::read(store.get(K::OVERLAY_HOLD_V1)).0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(entries: &[(&str, &str)]) -> PrefStore {
        PrefStore::with_snapshot("main", entries.iter().map(|(k, v)| (*k, *v)))
    }

    fn ctx() -> ViewCtx<'static> {
        ViewCtx {
            lang: Lang::En,
            now_ms: 0.0,
            in_game: false,
            fullscreen_hint: false,
            live: None,
            speech: false,
            config_status: "",
        }
    }

    fn bound(store: &PrefStore) -> OverlayModel {
        let mut model = OverlayModel::new();
        model.bind(store, &ctx());
        model
    }

    #[test]
    fn a_storage_change_of_a_card_key_is_a_confirmed_update_of_that_card_only() {
        let mut values = store(&[]);
        let mut model = bound(&values);
        assert_eq!(model.records[3].confirmed, Some(true));
        values.set_item(K::TIMERS_V1, "0");
        let effects = model.storage_changed(K::TIMERS_V1, &values);
        assert_eq!(effects, StorageEffects { poll_keys: false });
        assert_eq!(model.records[3].confirmed, Some(false));
        assert_eq!(model.records[1].confirmed, Some(true));
    }

    #[test]
    fn hold_and_hotkey_changes_ask_for_the_polled_keys_and_nothing_else_does() {
        let values = store(&[]);
        let mut model = bound(&values);
        for key in [K::OVERLAY_HOLD_V1, K::BUILD_HOTKEYS_V1] {
            assert!(model.storage_changed(key, &values).poll_keys, "{key}");
        }
        for key in [K::OVERLAY_OPACITY_V1, K::TIMERS_V1, K::MAYHEM_TIER_V1] {
            assert!(!model.storage_changed(key, &values).poll_keys, "{key}");
        }
    }

    #[test]
    fn a_display_value_change_resets_the_hotkey_line() {
        let values = store(&[]);
        let mut model = bound(&values);
        model.hotkey_status = None;
        model.storage_changed(K::OVERLAY_OPACITY_V1, &values);
        assert_eq!(model.hotkey_status, Some("settings.hotkeys.noTarget"));
        model.hotkey_status = None;
        model.storage_changed(K::TIMERS_V1, &values);
        assert_eq!(model.hotkey_status, None);
    }

    #[test]
    fn the_augment_watch_notes_only_changes_made_while_it_runs() {
        let values = store(&[]);
        let mut model = bound(&values);
        model.storage_changed(K::MAYHEM_TIER_V1, &values);
        assert!(!model.unwatch_augment());
        model.watch_augment();
        model.storage_changed(K::TIMERS_V1, &values);
        model.storage_changed(K::MAYHEM_TIER_V1, &values);
        assert!(model.unwatch_augment());
        assert!(!model.unwatch_augment());
    }

    #[test]
    fn the_augment_hand_over_runs_once_and_a_failure_marks_the_card() {
        let mut model = OverlayModel::new();
        assert!(model.begin_augment_sync());
        assert!(!model.begin_augment_sync());
        model.finish_augment_sync(false);
        assert!(model.records[AUGMENTS].error);
        assert!(model.begin_augment_sync());
        model.finish_augment_sync(true);
        assert!(!model.begin_augment_sync());
    }

    #[test]
    fn the_checklist_counts_a_busy_or_failed_card_as_it_last_confirmed() {
        let mut values = store(&[(K::TIMERS_V1, "0")]);
        let mut model = bound(&values);
        // Five cards default to on; timers is stored off.
        assert_eq!(model.modules_on(&values), 4);
        // Timers is being switched on: the write has not landed, still off.
        model.records[3].busy = true;
        values.set_item(K::TIMERS_V1, "1");
        assert_eq!(model.modules_on(&values), 4);
        model.records[3].busy = false;
        model.records[3].error = true;
        assert_eq!(model.modules_on(&values), 4);
        model.records[3].error = false;
        assert_eq!(model.modules_on(&values), 5);
    }

    #[test]
    fn an_unknown_card_is_not_counted() {
        let values = store(&[]);
        let model = bound(&values);
        // The loading-screen, jungler and relic owners have not answered yet.
        assert_eq!(model.modules_on(&values), 5);
    }

    #[test]
    fn a_detail_write_marks_its_card_or_the_global_line() {
        let values = store(&[]);
        let mut model = bound(&values);
        model.details_persisted(Some(ITEMS), false, &values);
        assert!(model.records[ITEMS].error);
        model.details_persisted(Some(ITEMS), true, &values);
        assert!(!model.records[ITEMS].error);
        model.details_persisted(None, false, &values);
        assert_eq!(model.control.view(false).status_error, Some(true));
        model.details_persisted(None, true, &values);
        assert_eq!(model.control.view(false).status_error, Some(false));
    }

    #[test]
    fn the_polled_keys_go_out_once_per_change() {
        let mut values = store(&[]);
        let mut model = bound(&values);
        assert_eq!(
            model.push_polled_keys(&values),
            Some(vec!["Tab".to_owned()])
        );
        assert_eq!(model.push_polled_keys(&values), None);
        values.set_item(K::BUILD_HOTKEYS_V1, r#"{"previous":"F5","next":""}"#);
        assert_eq!(
            model.push_polled_keys(&values),
            Some(vec!["Tab".to_owned(), "F5".to_owned()])
        );
    }
}
