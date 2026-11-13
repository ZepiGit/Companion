//! Overlay state built from the events contract.md section 3 lists.
//!
//! `apply` is pure: the caller hands in the event and the receipt time, and
//! the store records both. It owns no clock. Storage values live in the
//! `PrefStore` from `companion_core::prefs`; the master switch follows the
//! revision rule of `companion_core::overlay_control`.

use std::collections::BTreeSet;
use std::time::Duration;

use companion_core::items::ItemDb;
use companion_core::overlay::next_buy::press_build_hotkey;
use companion_core::overlay_control::OverlayControl;
use companion_core::prefs::{Mutation, PrefStore, RemoteChange};
use companion_ipc::events::{AppEvent, EventName};
use companion_ipc::payloads::{
    GlobalKeyPayload, LocalePayload, MoveModePayload, OverlayControlPayload,
};
use serde::de::DeserializeOwned;
use serde_json::Value;

/// One received event plus the time the caller says it arrived.
#[derive(Clone, Debug, PartialEq)]
pub struct Received<T> {
    pub value: T,
    pub received_at: Duration,
}

impl<T> Received<T> {
    pub fn received_at(&self) -> Duration {
        self.received_at
    }
}

/// A payload kept as JSON when the crate has no typed view of it yet.
/// Panel tickets deserialize their own snapshot out of `raw`.
#[derive(Clone, Debug, PartialEq)]
pub struct RawPayload {
    pub raw: Value,
}

/// Typed view of an event the shell itself reads. A payload that does not
/// match the type stays `None` in the fields; `raw` always holds what arrived.
#[derive(Clone, Debug, PartialEq)]
pub struct Parsed<T> {
    pub raw: Value,
    pub locale: Option<String>,
    pub on: Option<bool>,
    pub key: Option<String>,
    pub down: Option<bool>,
    pub enabled: Option<bool>,
    pub revision: Option<u64>,
    typed: Option<T>,
}

impl<T> Parsed<T> {
    fn from_value(raw: Value) -> Self
    where
        T: DeserializeOwned,
    {
        let typed = serde_json::from_value::<T>(raw.clone()).ok();
        Self {
            raw,
            locale: None,
            on: None,
            key: None,
            down: None,
            enabled: None,
            revision: None,
            typed,
        }
    }

    pub fn typed(&self) -> Option<&T> {
        self.typed.as_ref()
    }
}

impl Parsed<LocalePayload> {
    fn parse(raw: Value) -> Self {
        let mut parsed = Self::from_value(raw);
        parsed.locale = parsed.typed.as_ref().map(|payload| payload.locale.clone());
        parsed
    }
}

impl Parsed<MoveModePayload> {
    fn parse(raw: Value) -> Self {
        let mut parsed = Self::from_value(raw);
        parsed.on = parsed.typed.as_ref().map(|payload| payload.on);
        parsed
    }
}

impl Parsed<GlobalKeyPayload> {
    fn parse(raw: Value) -> Self {
        let mut parsed = Self::from_value(raw);
        if let Some(payload) = &parsed.typed {
            parsed.key = Some(payload.key.clone());
            parsed.down = Some(payload.down);
        }
        parsed
    }
}

impl Parsed<OverlayControlPayload> {
    fn parse(raw: Value) -> Self {
        let mut parsed = Self::from_value(raw);
        if let Some(payload) = &parsed.typed {
            parsed.enabled = Some(payload.enabled);
            parsed.revision = Some(payload.revision);
        }
        parsed
    }
}

impl Parsed<RawPayload> {
    fn parse(raw: Value) -> Self {
        let key = raw.get("key").and_then(Value::as_str).map(str::to_owned);
        Self {
            raw: raw.clone(),
            locale: None,
            on: None,
            key,
            down: None,
            enabled: None,
            revision: None,
            typed: Some(RawPayload { raw }),
        }
    }
}

/// The overlay's view of the world. One field per event the overlay window
/// consumes, each carrying the receipt time of the last accepted event.
#[derive(Clone, Debug)]
pub struct OverlayState {
    live: Option<Received<Parsed<RawPayload>>>,
    locale: Option<Received<Parsed<LocalePayload>>>,
    relic_timers: Option<Received<Parsed<RawPayload>>>,
    jungle_tracker: Option<Received<Parsed<RawPayload>>>,
    augment_selection: Option<Received<Parsed<RawPayload>>>,
    move_mode: Option<Received<Parsed<MoveModePayload>>>,
    overlay_control: Option<Received<Parsed<OverlayControlPayload>>>,
    global_key: Option<Received<Parsed<GlobalKeyPayload>>>,
    loading_screen: Option<Received<Parsed<RawPayload>>>,
    app_storage_changed: Option<Received<Parsed<RawPayload>>>,
    prefs: PrefStore,
    control: OverlayControl,
    down_keys: BTreeSet<String>,
}

impl Default for OverlayState {
    fn default() -> Self {
        Self::new()
    }
}

impl OverlayState {
    /// Empty state. The pref store uses the overlay window's source id, so an
    /// echo of its own `storage_set` is ignored the way `ui/storage.js` ignores it.
    pub fn new() -> Self {
        Self {
            live: None,
            locale: None,
            relic_timers: None,
            jungle_tracker: None,
            augment_selection: None,
            move_mode: None,
            overlay_control: None,
            global_key: None,
            loading_screen: None,
            app_storage_changed: None,
            prefs: PrefStore::new("overlay"),
            control: OverlayControl::new(),
            down_keys: BTreeSet::new(),
        }
    }

    /// Records `event` as received at `now`. Events the overlay does not
    /// consume are ignored. Pure: same inputs, same store.
    ///
    /// No item table is known here, so a build hotkey does nothing, as in the
    /// JS before `LolData.items` exists. The pipe loop uses
    /// [`apply_with`](Self::apply_with).
    pub fn apply(&mut self, event: &AppEvent, now: Duration) {
        // Without a table no press writes anything, so nothing is dropped here.
        let _ = self.apply_with(event, now, None);
    }

    /// [`apply`](Self::apply) with the item table of this moment, for the
    /// events in the order they arrive. A `global-key` press runs the build
    /// hotkey of ui/main.js:5886 right here, against the live payload, the
    /// stored bindings and the target exactly as the events before it left
    /// them: the JS handler runs at the event, not at the next frame. The
    /// target and mode it sets are in the prefs when this returns, so the next
    /// event sees them; the returned mutations are what the caller hands to
    /// its write chain, in order, under the lock that guards this store.
    #[must_use = "the returned writes still have to leave through the write chain"]
    pub fn apply_with(
        &mut self,
        event: &AppEvent,
        now: Duration,
        items: Option<&ItemDb>,
    ) -> Vec<Mutation> {
        let raw = serde_json::from_str::<Value>(event.payload.get()).unwrap_or(Value::Null);
        let mut writes = Vec::new();
        match event.name {
            EventName::Live => self.live = Some(received(Parsed::<RawPayload>::parse(raw), now)),
            EventName::Locale => {
                self.locale = Some(received(Parsed::<LocalePayload>::parse(raw), now))
            }
            EventName::RelicTimers => {
                self.relic_timers = Some(received(Parsed::<RawPayload>::parse(raw), now));
            }
            EventName::JungleTracker => {
                self.jungle_tracker = Some(received(Parsed::<RawPayload>::parse(raw), now));
            }
            EventName::AugmentSelection => {
                self.augment_selection = Some(received(Parsed::<RawPayload>::parse(raw), now));
            }
            EventName::MoveMode => {
                self.move_mode = Some(received(Parsed::<MoveModePayload>::parse(raw), now));
            }
            EventName::OverlayControl => self.apply_overlay_control(raw, now),
            EventName::GlobalKey => writes = self.apply_global_key(raw, now, items),
            EventName::LoadingScreen => {
                self.loading_screen = Some(received(Parsed::<RawPayload>::parse(raw), now));
            }
            EventName::AppStorageChanged => self.apply_storage(raw, now),
            // status, gameflow, summoner and the rest go to the main window.
            _ => {}
        }
        writes
    }

    /// Applies the `get_overlay_control` reply through the revision rule, so a
    /// stale snapshot cannot override an event that arrived first.
    pub fn apply_control_snapshot(&mut self, value: &Value) {
        let _ = self.control.accept(value);
    }

    /// Replaces the pref map with the `storage_initialize` snapshot. Values are
    /// strings on the wire, exactly as `PrefStore::with_snapshot` expects.
    pub fn apply_storage_snapshot<I, K, V>(&mut self, snapshot: I)
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        self.prefs = PrefStore::with_snapshot("overlay", snapshot);
    }

    fn apply_overlay_control(&mut self, raw: Value, now: Duration) {
        // The revision rule lives in companion_core. A stale reply is dropped
        // there and must not refresh the receipt time either.
        if self.control.accept(&raw) {
            self.overlay_control = Some(received(Parsed::<OverlayControlPayload>::parse(raw), now));
        }
    }

    fn apply_global_key(
        &mut self,
        raw: Value,
        now: Duration,
        items: Option<&ItemDb>,
    ) -> Vec<Mutation> {
        let parsed = Parsed::<GlobalKeyPayload>::parse(raw);
        let mut writes = Vec::new();
        // ui/overlay.js:214 — an edge without a key is ignored.
        if let (Some(key), Some(down)) = (parsed.key.clone(), parsed.down) {
            if key.is_empty() {
                return writes;
            }
            if down {
                // The handler of ui/main.js:5886 reads `wasInGame`, the owned
                // items, the table and the stored target and bindings as they
                // are at this event, and saves before the next event is
                // handled; the live payload is the latest one received.
                writes = press_build_hotkey(
                    &mut self.prefs,
                    items,
                    self.live.as_ref().map(|live| &live.value.raw),
                    &key,
                );
                self.down_keys.insert(key);
            } else {
                self.down_keys.remove(&key);
            }
        }
        self.global_key = Some(received(parsed, now));
        writes
    }

    fn apply_storage(&mut self, raw: Value, now: Duration) {
        let parsed = Parsed::<RawPayload>::parse(raw.clone());
        if let Ok(change) = serde_json::from_value::<RemoteChange>(raw) {
            // ui/overlay.js:223-227 — a hold-config change resets the poll,
            // and the backend reports the baseline "no keys held".
            let resets_keys = change.key == companion_core::prefs::keys::OVERLAY_HOLD_V1;
            self.prefs.apply_remote_change(&change);
            if resets_keys {
                self.down_keys.clear();
            }
        }
        self.app_storage_changed = Some(received(parsed, now));
    }

    pub fn live(&self) -> Option<&Received<Parsed<RawPayload>>> {
        self.live.as_ref()
    }

    pub fn locale(&self) -> Option<&Received<Parsed<LocalePayload>>> {
        self.locale.as_ref()
    }

    pub fn relic_timers(&self) -> Option<&Received<Parsed<RawPayload>>> {
        self.relic_timers.as_ref()
    }

    pub fn jungle_tracker(&self) -> Option<&Received<Parsed<RawPayload>>> {
        self.jungle_tracker.as_ref()
    }

    pub fn augment_selection(&self) -> Option<&Received<Parsed<RawPayload>>> {
        self.augment_selection.as_ref()
    }

    pub fn move_mode(&self) -> Option<&Received<Parsed<MoveModePayload>>> {
        self.move_mode.as_ref()
    }

    pub fn overlay_control(&self) -> Option<&Received<Parsed<OverlayControlPayload>>> {
        self.overlay_control.as_ref()
    }

    pub fn global_key(&self) -> Option<&Received<Parsed<GlobalKeyPayload>>> {
        self.global_key.as_ref()
    }

    pub fn loading_screen(&self) -> Option<&Received<Parsed<RawPayload>>> {
        self.loading_screen.as_ref()
    }

    pub fn app_storage_changed(&self) -> Option<&Received<Parsed<RawPayload>>> {
        self.app_storage_changed.as_ref()
    }

    pub fn prefs(&self) -> &PrefStore {
        &self.prefs
    }

    /// Mutable access for the shell's own writes (`AppStorage.setItem` of
    /// overlay.js:185-189). An echo of the overlay's own `storage_set` is
    /// ignored by the pref store, so a drag's position write must go through
    /// here instead of waiting for the event. The caller reports the returned
    /// mutation's ticket with `write_succeeded`/`write_failed`.
    pub fn prefs_mut(&mut self) -> &mut PrefStore {
        &mut self.prefs
    }

    pub fn down_keys(&self) -> &BTreeSet<String> {
        &self.down_keys
    }

    /// `window.overlayControl.isEnabled()`: unknown until the first snapshot,
    /// then the accepted revision's flag.
    pub fn overlays_allowed(&self) -> bool {
        self.control.is_enabled()
    }

    /// ui/overlay.js:236 — move mode is on only while the master switch allows
    /// overlays and the last `move-mode` event said so.
    pub fn moving(&self) -> bool {
        self.overlays_allowed()
            && self
                .move_mode
                .as_ref()
                .and_then(|mode| mode.value.on)
                .unwrap_or(false)
    }

    /// Language the panels should render in: `I18N.getLang()` of
    /// ui/i18n.js:22, the stored `uiLang_v1` while it is one of the language
    /// codes and English otherwise. The `locale` event is the game client's
    /// language; it only decides which item catalog is loaded and never
    /// becomes the UI language.
    pub fn language(&self) -> String {
        companion_core::i18n::ui_lang(&self.prefs).code().to_owned()
    }
}

fn received<T>(value: T, received_at: Duration) -> Received<T> {
    Received { value, received_at }
}
