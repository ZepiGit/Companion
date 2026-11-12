//! Event tap: mirrors every backend event into a broadcast channel without
//! touching the `app.emit` call sites.
//!
//! `listen_any` receives an event whatever its target, so one handler per
//! `EventName` sees everything the app emits. The pipe backend (ticket 23)
//! subscribes here to forward events to the out-of-process UI.

use companion_ipc::{AppEvent, EventName};
use serde_json::value::RawValue;
use std::cell::Cell;
use std::sync::Arc;
use tauri::{AppHandle, Listener, Runtime};
use tokio::sync::broadcast;

/// Slots in the channel. A subscriber that falls further behind than this
/// loses the oldest events (`RecvError::Lagged`) instead of stalling emitters.
const CAPACITY: usize = 256;

thread_local! {
    /// Set while the bus forwarder (`main.rs`) re-emits a bus event through
    /// `app.emit` on this thread. Tauri runs `listen_any` handlers synchronously
    /// on the emitting thread (`emit_filter` in tauri's event listener), so the
    /// mark is visible exactly during that re-emit. The tap then skips the
    /// event: it was published on the event bus, and tapping it would hand it
    /// to the pipe a second time.
    ///
    /// One gap stays: if the emit loses `emit_filter`'s `try_lock` race, Tauri
    /// defers it (`insert_pending`) and flushes it later on another thread,
    /// where the mark is gone. Such an event reaches the pipe once — today that
    /// is exactly the wanted delivery, and the store's revision rules absorb
    /// the duplicates this could cause once the pipe is fed from the bus.
    static BUS_REEMIT: Cell<bool> = const { Cell::new(false) };
}

/// Runs `f` with the bus re-emit mark set. This is the adapter side; the tap
/// skips marked events (see `BUS_REEMIT`).
pub fn as_bus_reemit<R>(f: impl FnOnce() -> R) -> R {
    BUS_REEMIT.with(|mark| mark.set(true));
    let result = f();
    BUS_REEMIT.with(|mark| mark.set(false));
    result
}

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
            if BUS_REEMIT.with(Cell::get) {
                // Re-emitted from the event bus; it reaches the pipe from the
                // bus, not from here (see `BUS_REEMIT`).
                return;
            }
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

    #[test]
    fn as_bus_reemit_sets_and_clears_the_mark() {
        assert!(!BUS_REEMIT.with(Cell::get));
        let seen = as_bus_reemit(|| BUS_REEMIT.with(Cell::get));
        assert!(seen, "innerhalb der Markierung ist das Kennzeichen gesetzt");
        assert!(!BUS_REEMIT.with(Cell::get), "danach ist es zurückgesetzt");
    }
}
