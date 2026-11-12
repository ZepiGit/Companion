//! In-process event bus for the backend modules.
//!
//! The moved modules no longer call `app.emit`: they publish here, and the Tauri
//! shell forwards every bus event to the webviews (adapter in `main.rs`). The
//! event tap (`event_tap.rs`) skips those re-emits, so each consumer — webview,
//! pipe, later the `InProcBackend` — receives an event exactly once.
//!
//! The channel mirrors the event tap (ticket 21): `broadcast` clones once per
//! subscriber, `AppEvent` is not `Clone`, so it carries `Arc<AppEvent>`; a full
//! channel drops the oldest event and a publish without subscribers is harmless.

use companion_ipc::{AppEvent, EventName};
use serde::Serialize;
use serde_json::value::RawValue;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;

use crate::lock_ext::LockExt;

/// Slots in the channel, same rationale and value as the event tap.
const CAPACITY: usize = 256;

/// Publishes backend events in-process. `Send + Sync` through the `broadcast`
/// sender, so the Tauri shell can `manage()` it.
pub struct EventBus {
    tx: broadcast::Sender<Arc<AppEvent>>,
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}

impl EventBus {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(CAPACITY);
        Self { tx }
    }

    /// Serializes `payload` once and puts it on the channel. The JSON text is
    /// kept as `RawValue`, so a forwarder re-emits the exact bytes. Fails only
    /// if the payload cannot be serialized.
    pub fn publish(&self, name: EventName, payload: impl Serialize) -> Result<(), String> {
        let json = serde_json::to_string(&payload).map_err(|error| error.to_string())?;
        let payload = RawValue::from_string(json).map_err(|error| error.to_string())?;
        // `send` never blocks: a full channel overwrites the oldest slot, and
        // without subscribers it only errors, which is fine.
        let _ = self.tx.send(Arc::new(AppEvent { name, payload }));
        Ok(())
    }

    /// A new receiver that sees every event published from now on.
    pub fn subscribe(&self) -> broadcast::Receiver<Arc<AppEvent>> {
        self.tx.subscribe()
    }
}

/// Recognizes bus re-emits by event identity, not by thread.
///
/// The forwarder registers the exact (event name, payload bytes) pair before
/// it re-emits a bus event through the Tauri event system; the tap consumes
/// the registration when the delivery reaches it. The mark therefore travels
/// WITH the event — inline under Tauri's handler lock or later through its
/// pending queue (`flush_pending` runs inside the emitting call and can
/// deliver other events' pending entries in the same window). A foreign event
/// never matches a registration and is never dropped, which a thread-local
/// mark cannot guarantee.
///
/// A plain set would not do: two bus events with byte-identical payloads can
/// be in flight at once (the first parked in the pending queue while the
/// second is delivered inline), so registrations count per identity.
#[derive(Clone, Default)]
pub struct ReemitFilter {
    in_flight: Arc<Mutex<InFlight>>,
}

/// Registration table: identity -> deliveries currently in flight.
type InFlight = HashMap<(EventName, Box<str>), usize>;

impl ReemitFilter {
    /// Registers one delivery of this identity. Called by the forwarder
    /// before it emits; consumed by the tap when the event arrives.
    pub fn register(&self, name: EventName, payload: &str) {
        *self
            .in_flight
            .lock_recover()
            .entry((name, Box::from(payload)))
            .or_insert(0) += 1;
    }

    /// `true` when this delivery is a registered bus re-emit; consumes the
    /// registration. A foreign identity never matches.
    pub fn take(&self, name: EventName, payload: &str) -> bool {
        let mut in_flight = self.in_flight.lock_recover();
        let key = (name, Box::from(payload));
        match in_flight.get_mut(&key) {
            Some(count) if *count > 0 => {
                *count -= 1;
                if *count == 0 {
                    in_flight.remove(&key);
                }
                true
            }
            _ => false,
        }
    }

    /// Drops a registration whose delivery will never arrive (the emit
    /// failed), so a later identical event is treated as ordinary.
    pub fn unregister(&self, name: EventName, payload: &str) {
        self.take(name, payload);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tokio::sync::broadcast::error::TryRecvError;

    #[tokio::test]
    async fn subscriber_receives_the_event_with_untouched_payload() {
        let bus = EventBus::new();
        let mut rx = bus.subscribe();
        bus.publish(
            EventName::AppStorageChanged,
            json!({ "key": "uiTheme_v1", "value": "oled", "sourceId": "backend" }),
        )
        .unwrap();
        let event = rx.try_recv().unwrap();
        assert_eq!(event.name, EventName::AppStorageChanged);
        assert_eq!(
            event.payload.get(),
            r#"{"key":"uiTheme_v1","value":"oled","sourceId":"backend"}"#
        );
    }

    #[test]
    fn publish_without_subscriber_is_harmless() {
        let bus = EventBus::new();
        assert!(bus
            .publish(
                EventName::Status,
                json!({ "source": "lcu", "state": "connected" })
            )
            .is_ok());
    }

    #[test]
    fn a_full_channel_drops_the_oldest_event_and_never_blocks() {
        let bus = EventBus::new();
        let mut rx = bus.subscribe();
        for i in 0..=CAPACITY {
            bus.publish(EventName::Live, json!({ "n": i })).unwrap();
        }
        // 257 events into 256 slots: event 0 is gone, the receiver is told.
        assert!(matches!(rx.try_recv(), Err(TryRecvError::Lagged(1))));
        assert_eq!(rx.try_recv().unwrap().payload.get(), r#"{"n":1}"#);
    }

    /// The review's blocker case: while a bus re-emit is in flight (its
    /// identity stays registered until the delivery happens — Tauri may
    /// deliver it late through the pending queue), a direct emit from another
    /// task must never be filtered.
    #[test]
    fn a_foreign_event_is_never_filtered_while_a_reemit_is_in_flight() {
        let filter = ReemitFilter::default();
        let reemit = r#"{"key":"jungleTracker_v1","value":"{}","sourceId":"backend"}"#;
        filter.register(EventName::AppStorageChanged, reemit);

        // A direct emit from another task, delivered in the same window:
        assert!(!filter.take(EventName::GlobalKey, r#"{"key":"Tab","down":true}"#));
        // Same name, different payload bytes: still foreign.
        assert!(!filter.take(
            EventName::AppStorageChanged,
            r#"{"key":"other","sourceId":"main"}"#
        ));

        // The pending flush finally delivers the re-emit itself: recognized
        // exactly once, on whichever thread the flush runs.
        assert!(filter.take(EventName::AppStorageChanged, reemit));
        assert!(!filter.take(EventName::AppStorageChanged, reemit));
    }

    #[test]
    fn identical_payloads_in_flight_are_counted_per_delivery() {
        let filter = ReemitFilter::default();
        let payload = r#"{"n":1}"#;
        // Two bus events with byte-identical payloads: the first can sit in
        // Tauri's pending queue while the second is delivered inline. Both
        // deliveries must be recognized, a third identical one must not.
        filter.register(EventName::Live, payload);
        filter.register(EventName::Live, payload);
        assert!(filter.take(EventName::Live, payload));
        assert!(filter.take(EventName::Live, payload));
        assert!(!filter.take(EventName::Live, payload));
    }

    #[test]
    fn unregister_drops_a_registration_that_will_never_be_delivered() {
        let filter = ReemitFilter::default();
        filter.register(EventName::Status, r#""x""#);
        filter.unregister(EventName::Status, r#""x""#);
        assert!(!filter.take(EventName::Status, r#""x""#));
    }
}
