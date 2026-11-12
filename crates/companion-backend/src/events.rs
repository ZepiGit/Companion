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
use std::sync::Arc;
use tokio::sync::broadcast;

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
}
