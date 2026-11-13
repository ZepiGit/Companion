//! Event tap: the pipe's event source. Two feeds land in one channel:
//!
//! - `listen_any` mirrors every event the app emits directly (commands,
//!   watchers, window code) — one handler per `EventName` sees it whatever
//!   its target.
//! - the bus forwarder (`main.rs`) hands bus events in with
//!   [`EventTap::forward_bus_event`], which feeds the channel in bus order
//!   AND re-emits the event for the webviews. That re-emit is registered by
//!   identity first, so the `listen_any` handler drops exactly this delivery
//!   and the pipe receives a bus event once, never twice — however or
//!   whenever Tauri schedules the emit. The exception is the constructed
//!   collision documented on [`EventTap::tapped`]: a byte-identical foreign
//!   event arriving first consumes the registration, and that bus event then
//!   reaches the pipe twice.

use companion_backend::events::ReemitFilter;
use companion_ipc::{AppEvent, EventName};
use serde_json::value::RawValue;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Listener, Runtime};
use tokio::sync::broadcast;

/// Slots in the channel. A subscriber that falls further behind than this
/// loses the oldest events (`RecvError::Lagged`) instead of stalling emitters.
const CAPACITY: usize = 256;

/// Broadcast hub for backend events, kept as Tauri managed state.
///
/// `broadcast` clones every item once per subscriber and `AppEvent` is not
/// `Clone` (it owns a boxed `RawValue`), so the channel carries `Arc<AppEvent>`:
/// one allocation per event, shared by all subscribers.
#[derive(Clone)]
pub struct EventTap {
    tx: broadcast::Sender<Arc<AppEvent>>,
    reemits: ReemitFilter,
}

impl EventTap {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(CAPACITY);
        Self {
            tx,
            reemits: ReemitFilter::default(),
        }
    }

    /// A new receiver that sees every event published from now on.
    // The pipe backend (ticket 23) is the first caller; the tap itself must
    // already be exposed so the state shape does not change then.
    #[allow(dead_code)]
    pub fn subscribe(&self) -> broadcast::Receiver<Arc<AppEvent>> {
        self.tx.subscribe()
    }

    /// The delivery decision for one event that reached the `listen_any`
    /// handler: a registered bus re-emit is dropped (the pipe already has it,
    /// fed from the bus in bus order); every other event is wrapped for the
    /// channel. Recognition is by event identity (`ReemitFilter`), never by
    /// thread — a foreign event with a different identity, delivered in the
    /// same window inline or through Tauri's pending flush, never matches and
    /// is never dropped.
    ///
    /// The guaranteed edge: a byte-identical foreign event arriving BEFORE
    /// the re-emit matches too (a delivery carries no sender). It consumes
    /// the registration and is dropped, the re-emit itself passes the tap,
    /// and the pipe — fed directly from the bus AND through the tap — sees
    /// that bus event twice instead of once.
    fn tapped(&self, name: EventName, payload: &str) -> Option<AppEvent> {
        if self.reemits.take(name, payload) {
            return None;
        }
        wrap(name, payload)
    }

    fn publish(&self, event: AppEvent) {
        // `send` never blocks: when the channel is full the oldest slot is
        // overwritten. It only errors when nobody listens, which is fine.
        let _ = self.tx.send(Arc::new(event));
    }

    /// Hands one bus event to the pipe and forwards it to the webviews.
    ///
    /// The pipe is fed here, from the bus, so bus events reach it in bus
    /// order and exactly once no matter how the webview emit is scheduled.
    /// The emit's identity is registered first: Tauri runs `listen_any`
    /// handlers synchronously, but a delivery can also sit in the pending
    /// queue and flush later — the identity travels with the event, not with
    /// the thread, so exactly this delivery is skipped and nothing else.
    ///
    /// The pipe feed stays best effort. The error of the webview emit is
    /// returned, so a caller that waits for the delivery (the replay command)
    /// sees it; the queued forwarder logs it.
    pub fn forward_bus_event<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        event: Arc<AppEvent>,
    ) -> Result<(), String> {
        self.reemits.register(event.name, event.payload.get());
        let _ = self.tx.send(Arc::clone(&event));
        app.emit(event.name.as_str(), event.payload.as_ref())
            .map_err(|error| {
                // No delivery will follow, so the registration must not swallow a
                // later identical event.
                self.reemits.unregister(event.name, event.payload.get());
                error.to_string()
            })
    }
}

/// Packs a Tauri event payload (JSON text) into an `AppEvent`. The text is kept
/// as `RawValue` so the forwarded bytes equal what `emit` serialized. Anything
/// that is not exactly one JSON value yields `None`.
pub fn wrap(name: EventName, payload_json: &str) -> Option<AppEvent> {
    let payload = RawValue::from_string(payload_json.to_owned()).ok()?;
    Some(AppEvent { name, payload })
}

/// Registers one `listen_any` handler per wire event name, all feeding `tap`.
pub fn start<R: Runtime>(app: &AppHandle<R>, tap: &EventTap) {
    for name in EventName::ALL {
        let tap = tap.clone();
        app.listen_any(name.as_str(), move |event| {
            if let Some(app_event) = tap.tapped(name, event.payload()) {
                tap.publish(app_event);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::broadcast::error::TryRecvError;

    #[test]
    fn wrap_keeps_valid_json_byte_for_byte() {
        // Spacing and key order must survive: the payload is not re-serialized.
        let json = r#"{"phase": "ChampSelect",  "n":1}"#;
        let event = wrap(EventName::Gameflow, json).expect("valid JSON is wrapped");
        assert_eq!(event.name, EventName::Gameflow);
        assert_eq!(event.payload.get(), json);
    }

    #[test]
    fn wrap_accepts_scalar_and_null_payloads() {
        // `app.emit("x", ())` serializes to `null`; that is a legal payload.
        assert!(wrap(EventName::MoveMode, "true").is_some());
        assert!(wrap(EventName::Status, "null").is_some());
    }

    #[test]
    fn wrap_rejects_invalid_json() {
        assert!(wrap(EventName::Status, "{not json").is_none());
        assert!(wrap(EventName::Status, r#"{"a":1} trailing"#).is_none());
    }

    #[test]
    fn wrap_rejects_empty_string() {
        assert!(wrap(EventName::Live, "").is_none());
    }

    #[test]
    fn full_channel_drops_the_oldest_event_and_never_blocks() {
        let tap = EventTap::new();
        let mut rx = tap.subscribe();
        for i in 0..=CAPACITY {
            tap.publish(wrap(EventName::Live, &i.to_string()).unwrap());
        }
        // 257 events into 256 slots: event 0 is gone, the receiver is told.
        assert!(matches!(rx.try_recv(), Err(TryRecvError::Lagged(1))));
        assert_eq!(rx.try_recv().unwrap().payload.get(), "1");
    }

    #[test]
    fn publish_without_subscriber_is_harmless() {
        EventTap::new().publish(wrap(EventName::Locale, r#""de""#).unwrap());
    }

    /// The review's blocker case, at the tap level: while a bus re-emit is in
    /// flight, a competing direct emit from another task must pass, and the
    /// re-emit itself must be dropped exactly once whenever it is delivered.
    #[test]
    fn tapped_skips_only_the_registered_reemit_and_never_a_foreign_event() {
        let tap = EventTap::new();
        let reemit = r#"{"key":"jungleTracker_v1","value":"{}","sourceId":"backend"}"#;
        tap.reemits.register(EventName::AppStorageChanged, reemit);

        // A direct emit from another task, delivered during the re-emit:
        let direct = tap
            .tapped(EventName::GlobalKey, r#"{"key":"Tab","down":true}"#)
            .expect("fremdes Event darf nicht gefiltert werden");
        assert_eq!(direct.name, EventName::GlobalKey);
        // Same name, different payload bytes: still foreign.
        assert!(tap
            .tapped(
                EventName::AppStorageChanged,
                r#"{"key":"other","sourceId":"main"}"#
            )
            .is_some());

        // The re-emit arrives (inline or via a pending flush): dropped once.
        assert!(tap.tapped(EventName::AppStorageChanged, reemit).is_none());
        // A later identical delivery is an ordinary event again.
        assert!(tap.tapped(EventName::AppStorageChanged, reemit).is_some());
    }

    #[test]
    fn tapped_keeps_the_channel_order_across_both_feeds() {
        let tap = EventTap::new();
        let mut rx = tap.subscribe();
        // Bus re-emit in flight, then a direct event, then the re-emit itself.
        let reemit = r#"{"v":1}"#;
        tap.reemits.register(EventName::Live, reemit);
        let direct = tap.tapped(EventName::MoveMode, "true").unwrap();
        tap.publish(direct);
        assert!(tap.tapped(EventName::Live, reemit).is_none());
        let late = tap.tapped(EventName::Live, reemit).unwrap();
        tap.publish(late);
        // The channel holds the direct event and the late delivery, in order.
        assert_eq!(rx.try_recv().unwrap().name, EventName::MoveMode);
        assert_eq!(rx.try_recv().unwrap().payload.get(), reemit);
    }
}
