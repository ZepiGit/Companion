//! Event tap: mirrors every backend event into a broadcast channel without
//! touching the `app.emit` call sites.
//!
//! `listen_any` receives an event whatever its target, so one handler per
//! `EventName` sees everything the app emits. The pipe backend (ticket 23)
//! subscribes here to forward events to the out-of-process UI.

use companion_ipc::{AppEvent, EventName};
use serde_json::value::RawValue;
use std::sync::Arc;
use tauri::{AppHandle, Listener, Runtime};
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
}

impl EventTap {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(CAPACITY);
        Self { tx }
    }

    /// A new receiver that sees every event published from now on.
    // The pipe backend (ticket 23) is the first caller; the tap itself must
    // already be exposed so the state shape does not change then.
    #[allow(dead_code)]
    pub fn subscribe(&self) -> broadcast::Receiver<Arc<AppEvent>> {
        self.tx.subscribe()
    }

    fn publish(&self, event: AppEvent) {
        // `send` never blocks: when the channel is full the oldest slot is
        // overwritten. It only errors when nobody listens, which is fine.
        let _ = self.tx.send(Arc::new(event));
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
            if let Some(app_event) = wrap(name, event.payload()) {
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
}
