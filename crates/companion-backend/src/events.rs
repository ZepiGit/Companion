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
//! It is the best-effort path, like the pipe: a shell's forwarder task reads it.
//!
//! A consumer that must not miss an event takes [`EventBus::subscribe_lossless`]
//! instead: every event of both publish paths is put on that subscriber's own
//! unbounded queue inside the publishing call, in publish order, the way the
//! Tauri shell's `app.emit` reaches its windows without a lossy hop. The
//! in-process backend's event stream is such a subscriber.
//!
//! Two paths leave the bus. [`EventBus::publish`] is the queued one: the event
//! reaches a forwarder task later, in publish order, and a lagging receiver
//! loses the oldest events. It suits events nobody reacts to in the same step
//! (storage changes, which are published under the storage lock).
//! [`EventBus::publish_sync`] is the direct one for the runtime events of the
//! LCU, live client, game watcher and loading screen. The shell's sink runs
//! inside the call, on the publishing thread, so Rust listeners and the webview
//! queue see the event before the publisher continues, in call order, and no
//! channel sits in between that could drop it.

use companion_ipc::{AppEvent, EventName};
use serde::Serialize;
use serde_json::value::RawValue;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use tokio::sync::{broadcast, mpsc};

use crate::lock_ext::LockExt;

/// Slots in the channel, same rationale and value as the event tap.
const CAPACITY: usize = 256;

/// Receives every [`EventBus::publish_sync`] event inside the publishing call.
/// An `Err` is the delivery failure, handed back to the publisher.
type Sink = Box<dyn Fn(DeliveredEvent) -> Result<(), String> + Send + Sync>;

thread_local! {
    /// Sink gates (by address) that this thread is currently delivering
    /// through, innermost last. A publish from inside a sink call finds its own
    /// gate here and delivers inline instead of waiting for itself.
    static DELIVERING: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

/// Publishes backend events in-process. `Send + Sync` through the `broadcast`
/// sender, so the Tauri shell can `manage()` it.
pub struct EventBus {
    tx: broadcast::Sender<Arc<AppEvent>>,
    sink: OnceLock<Sink>,
    /// Queues of the lossless subscribers. A leaf lock: held only to push into
    /// the queues, never while calling anything else.
    lossless: Mutex<Vec<mpsc::UnboundedSender<DeliveredEvent>>>,
    /// Serializes the sink calls, so every consumer of the sink sees one total
    /// order no matter which threads publish.
    gate: Mutex<()>,
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}

impl EventBus {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(CAPACITY);
        Self {
            tx,
            sink: OnceLock::new(),
            lossless: Mutex::new(Vec::new()),
            gate: Mutex::new(()),
        }
    }

    /// Serializes `payload` once. The JSON text is kept as `RawValue`, so every
    /// consumer re-emits the exact bytes. Fails only if the payload cannot be
    /// serialized.
    fn encode(name: EventName, payload: impl Serialize) -> Result<DeliveredEvent, String> {
        let json = serde_json::to_string(&payload).map_err(|error| error.to_string())?;
        let payload = RawValue::from_string(json).map_err(|error| error.to_string())?;
        Ok(Arc::new(AppEvent { name, payload }))
    }

    /// Puts the event on the channel, for a forwarder to deliver later. Fails
    /// only if the payload cannot be serialized.
    pub fn publish(&self, name: EventName, payload: impl Serialize) -> Result<(), String> {
        let event = Self::encode(name, payload)?;
        self.fan_out(&event);
        // `send` never blocks: a full channel overwrites the oldest slot, and
        // without subscribers it only errors, which is fine.
        let _ = self.tx.send(event);
        Ok(())
    }

    /// Installs the sink of [`EventBus::publish_sync`]. Only the first call
    /// takes effect; a second one is refused so the delivery target cannot
    /// change under running publishers.
    pub fn set_sink(
        &self,
        sink: impl Fn(DeliveredEvent) -> Result<(), String> + Send + Sync + 'static,
    ) -> Result<(), String> {
        self.sink
            .set(Box::new(sink))
            .map_err(|_| "event sink is already set".to_owned())
    }

    /// Hands the event to the sink inside this call and returns after the sink
    /// has returned. Calls are serialized, so the sink sees them one at a time
    /// in one total order; a publish from inside the sink (a Rust listener that
    /// publishes) is delivered right there, as a nested emit would have been.
    /// The channel is not involved, so nothing is dropped under load.
    ///
    /// The sink's error is the result of this call, as the error of the direct
    /// `app.emit` was; callers that never looked at it (the runtime events of
    /// the watchers) discard it, the replay passes it on.
    ///
    /// The sink runs while this call holds the bus's serialization gate: the
    /// caller must hold no lock that the sink or a listener reached through it
    /// takes again, or the thread waits for itself.
    ///
    /// Without a sink (a backend that runs without a shell) the event goes to
    /// the channel like [`EventBus::publish`], so subscribers still see it.
    /// Lossless subscribers get it in either case, before the sink runs.
    pub fn publish_sync(&self, name: EventName, payload: impl Serialize) -> Result<(), String> {
        let event = Self::encode(name, payload)?;
        let Some(sink) = self.sink.get() else {
            self.fan_out(&event);
            let _ = self.tx.send(event);
            return Ok(());
        };
        let gate_id = &self.gate as *const Mutex<()> as usize;
        if DELIVERING.with(|held| held.borrow().contains(&gate_id)) {
            // Queued before the sink runs, so what the sink publishes in turn
            // comes after the event that caused it.
            self.fan_out(&event);
            return sink(event);
        }
        let _turn = self.gate.lock_recover();
        let _delivering = Delivering::enter(gate_id);
        // Inside the gate: the lossless queues see the order the sink sees.
        self.fan_out(&event);
        sink(event)
    }

    /// A subscription that loses nothing: it gets every event of
    /// [`EventBus::publish`] and [`EventBus::publish_sync`] published from now
    /// on, in publish order, on its own unbounded queue. The queue grows for as
    /// long as the receiver does not read, so a consumer must keep reading (or
    /// drop the receiver, which ends the subscription).
    pub fn subscribe_lossless(&self) -> mpsc::UnboundedReceiver<DeliveredEvent> {
        let (queue, receiver) = mpsc::unbounded_channel();
        self.lossless.lock_recover().push(queue);
        receiver
    }

    /// Pushes the event onto every lossless queue and forgets the queues whose
    /// receiver is gone. Never blocks: the queues are unbounded.
    fn fan_out(&self, event: &DeliveredEvent) {
        self.lossless
            .lock_recover()
            .retain(|queue| queue.send(Arc::clone(event)).is_ok());
    }

    /// A new receiver that sees every event published from now on. Lossy: a
    /// receiver that falls 256 events behind loses the oldest.
    pub fn subscribe(&self) -> broadcast::Receiver<Arc<AppEvent>> {
        self.tx.subscribe()
    }
}

/// Marks this thread as delivering through a gate for as long as it lives, also
/// when the sink panics.
struct Delivering;

impl Delivering {
    fn enter(gate_id: usize) -> Self {
        DELIVERING.with(|held| held.borrow_mut().push(gate_id));
        Self
    }
}

impl Drop for Delivering {
    fn drop(&mut self) {
        DELIVERING.with(|held| {
            held.borrow_mut().pop();
        });
    }
}

/// Recognizes bus re-emits by event identity, not by thread.
///
/// The forwarder registers the exact (event name, payload bytes) pair before
/// it re-emits a bus event through the Tauri event system; the tap consumes
/// the registration when the delivery reaches it. The mark therefore travels
/// WITH the event — inline under Tauri's handler lock or later through its
/// pending queue (`flush_pending` runs inside the emitting call and can
/// deliver other events' pending entries in the same window).
///
/// The guarantee is per identity: a foreign event with a different identity
/// never matches a registration and is never dropped. A byte-identical
/// foreign event DOES match — a delivery carries no sender — so if it arrives
/// before the re-emit, it consumes the registration and is dropped at the tap
/// while the re-emit itself passes through; a consumer fed both directly and
/// through the tap then sees that event twice instead of once.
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

/// One delivered bus event: the channel's `Arc`, handed to the closure as-is,
/// so the forwarder never copies a payload and the channel format is kept.
pub type DeliveredEvent = Arc<AppEvent>;

/// Handle of a spawned forwarder. The subscription exists from the moment
/// [`spawn_forwarder`] returns; dropping the `EventBus` closes the channel
/// and ends the task, which [`BusReceiver::join`] awaits.
pub struct BusReceiver {
    handle: tokio::task::JoinHandle<()>,
}

impl BusReceiver {
    /// Awaits the end of the forwarder task. The task ends once the channel
    /// closes (the bus was dropped); one that only ever receives runs forever.
    pub async fn join(self) {
        let _ = self.handle.await;
    }
}

/// Spawns the bus forwarder: subscribes synchronously, then runs a task that
/// hands every event to `on_event`, in publish order.
///
/// The subscription is taken HERE, before the task exists — the startup
/// contract this function exists for. The very first write can publish before
/// the task is first scheduled, and a publish without a subscriber is dropped
/// by design (`a_publish_without_any_subscriber_never_reaches_a_later_receiver`);
/// a receiver created inside the task would open exactly that window. The
/// oracle `a_forwarder_publish_to_before_its_first_scheduling_receives_the_event`
/// fails if the subscription moves back into the task. Callers must run this
/// inside a tokio runtime context (`tokio::spawn`); the Tauri shell enters one
/// with `async_runtime::block_on` from its setup hook.
pub fn spawn_forwarder<F>(bus: &EventBus, on_event: F) -> BusReceiver
where
    F: Fn(DeliveredEvent) + Send + 'static,
{
    let mut receiver = bus.subscribe();
    let handle = tokio::spawn(async move {
        loop {
            match receiver.recv().await {
                Ok(event) => on_event(event),
                Err(broadcast::error::RecvError::Lagged(count)) => {
                    tracing::warn!("Event-Bus hat {count} Events verworfen");
                }
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    });
    BusReceiver { handle }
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

    /// The startup guarantee the forwarder relies on:
    /// the receiver exists before the first publish, so the very first
    /// storage event is received. `main.rs` therefore creates the receiver
    /// synchronously before it spawns the forwarder task.
    #[test]
    fn a_publish_right_after_subscribing_is_received() {
        let bus = EventBus::new();
        let mut rx = bus.subscribe();
        bus.publish(
            EventName::AppStorageChanged,
            json!({ "key": "uiTheme_v1", "value": "oled", "sourceId": "backend" }),
        )
        .unwrap();
        let event = rx
            .try_recv()
            .expect("der erste Publish hat einen Subscriber");
        assert_eq!(event.name, EventName::AppStorageChanged);
        assert_eq!(
            event.payload.get(),
            r#"{"key":"uiTheme_v1","value":"oled","sourceId":"backend"}"#
        );
    }

    /// The lost-event window the forwarder must not open: a publish with no
    /// subscriber is dropped by design and never reaches a receiver created
    /// afterwards. This is what the first storage write would hit if the
    /// receiver were created inside the spawned task instead of before it.
    #[test]
    fn a_publish_without_any_subscriber_never_reaches_a_later_receiver() {
        let bus = EventBus::new();
        bus.publish(
            EventName::AppStorageChanged,
            json!({ "key": "uiTheme_v1", "value": "oled", "sourceId": "backend" }),
        )
        .unwrap();
        let mut rx = bus.subscribe();
        assert!(
            rx.try_recv().is_err(),
            "verlorene Events kommen nicht zurück"
        );
    }

    /// The oracle at the productive startup edge: the
    /// forwarder is spawned and a publish happens IMMEDIATELY, before any
    /// yield. The test runtime is current-thread, so the spawned task cannot
    /// run before the first await — the delivery must come from the
    /// subscription that `spawn_forwarder` takes synchronously. Moving that
    /// subscription into the task fails this test.
    #[tokio::test]
    async fn a_forwarder_publish_to_before_its_first_scheduling_receives_the_event() {
        let bus = EventBus::new();
        let received = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&received);
        let receiver = spawn_forwarder(&bus, move |event| {
            sink.lock()
                .unwrap()
                .push((event.name, event.payload.get().to_owned()));
        });
        // No await between spawn_forwarder and this publish: the task has not
        // run yet. This is the window the previous wiring had.
        bus.publish(
            EventName::AppStorageChanged,
            json!({ "key": "uiTheme_v1", "value": "oled", "sourceId": "backend" }),
        )
        .unwrap();
        // Bounded hand-off: every yield lets the runtime run the task, which
        // finds the event already buffered by its synchronous subscription.
        for _ in 0..64 {
            if !received.lock().unwrap().is_empty() {
                break;
            }
            tokio::task::yield_now().await;
        }
        let got: Vec<_> = received.lock().unwrap().clone();
        assert_eq!(
            got,
            vec![(
                EventName::AppStorageChanged,
                r#"{"key":"uiTheme_v1","value":"oled","sourceId":"backend"}"#.to_owned()
            )],
            "ein Publish vor der ersten Planung muss ankommen"
        );
        // Termination proof: dropping the bus closes the channel and ends the
        // task. (The assert above fails before this join — a wiring that
        // subscribes inside the task loses the event here, red instead of a
        // hang.)
        drop(bus);
        receiver.join().await;
    }

    #[test]
    fn a_lossless_subscriber_keeps_every_event_of_both_paths_past_the_channel_size() {
        let bus = EventBus::new();
        let mut lossy = bus.subscribe();
        let mut lossless = bus.subscribe_lossless();
        for n in 0..=CAPACITY * 2 {
            if n % 2 == 0 {
                bus.publish(EventName::Live, json!({ "n": n })).unwrap();
            } else {
                bus.publish_sync(EventName::Live, json!({ "n": n }))
                    .unwrap();
            }
        }
        // The best-effort channel overflowed; the lossless queue did not.
        assert!(matches!(lossy.try_recv(), Err(TryRecvError::Lagged(_))));
        for n in 0..=CAPACITY * 2 {
            let event = lossless.try_recv().expect("nothing was dropped");
            assert_eq!(event.payload.get(), format!(r#"{{"n":{n}}}"#));
        }
        assert!(lossless.try_recv().is_err());
    }

    #[test]
    fn a_lossless_subscriber_sees_an_event_before_what_the_sink_publishes_for_it() {
        let bus = Arc::new(EventBus::new());
        let mut lossless = bus.subscribe_lossless();
        let inner = Arc::clone(&bus);
        bus.set_sink(move |event| {
            if event.name == EventName::Gameflow {
                inner
                    .publish_sync(EventName::RelicTimers, json!({ "reset": true }))
                    .unwrap();
            }
            Ok(())
        })
        .unwrap();

        bus.publish_sync(EventName::Gameflow, json!({ "phase": "EndOfGame" }))
            .unwrap();

        assert_eq!(lossless.try_recv().unwrap().name, EventName::Gameflow);
        assert_eq!(lossless.try_recv().unwrap().name, EventName::RelicTimers);
    }

    #[test]
    fn a_dropped_lossless_receiver_is_forgotten() {
        let bus = EventBus::new();
        drop(bus.subscribe_lossless());
        bus.publish(EventName::Live, json!({})).unwrap();
        assert!(bus.lossless.lock().unwrap().is_empty());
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

    type Seen = Arc<Mutex<Vec<(EventName, String)>>>;

    fn recording_sink(bus: &EventBus) -> Seen {
        let seen: Seen = Arc::default();
        let log = Arc::clone(&seen);
        bus.set_sink(move |event| {
            log.lock()
                .unwrap()
                .push((event.name, event.payload.get().to_owned()));
            Ok(())
        })
        .unwrap();
        seen
    }

    /// A delivery failure of the sink is the result of the publish, in the
    /// direct call and in a nested one; the event still counts as handed over.
    #[test]
    fn publish_sync_returns_the_error_of_the_sink() {
        let bus = EventBus::new();
        let calls = Arc::new(Mutex::new(0_usize));
        let counted = Arc::clone(&calls);
        bus.set_sink(move |event| {
            *counted.lock().unwrap() += 1;
            Err(format!("no delivery of {}", event.name))
        })
        .unwrap();
        assert_eq!(
            bus.publish_sync(EventName::Status, json!("x")),
            Err("no delivery of status".to_owned())
        );
        assert_eq!(*calls.lock().unwrap(), 1);
        // The gate was released: a later publish reaches the sink again.
        assert!(bus.publish_sync(EventName::Status, json!("y")).is_err());
        assert_eq!(*calls.lock().unwrap(), 2);
    }

    #[test]
    fn a_nested_publish_gets_the_sink_error_too() {
        let bus = Arc::new(EventBus::new());
        let nested = Arc::new(Mutex::new(None));
        {
            let (inner_bus, nested) = (Arc::clone(&bus), Arc::clone(&nested));
            bus.set_sink(move |event| {
                if event.payload.get() == r#""outer""# {
                    *nested.lock().unwrap() =
                        Some(inner_bus.publish_sync(EventName::Status, json!("inner")));
                    Ok(())
                } else {
                    Err("inner failed".to_owned())
                }
            })
            .unwrap();
        }
        bus.publish_sync(EventName::Status, json!("outer")).unwrap();
        assert_eq!(
            nested.lock().unwrap().clone(),
            Some(Err("inner failed".to_owned()))
        );
    }

    /// The old `app.emit` contract: when the call returns, the listener has
    /// already seen the event.
    #[test]
    fn publish_sync_reaches_the_sink_before_it_returns_and_in_call_order() {
        let bus = EventBus::new();
        let seen = recording_sink(&bus);
        for n in 0..5 {
            bus.publish_sync(EventName::Gameflow, json!({ "n": n }))
                .unwrap();
            assert_eq!(
                seen.lock().unwrap().len(),
                n + 1,
                "the event {n} must be delivered inside its own publish_sync call"
            );
        }
        let payloads: Vec<_> = seen.lock().unwrap().iter().map(|e| e.1.clone()).collect();
        assert_eq!(
            payloads,
            [
                r#"{"n":0}"#,
                r#"{"n":1}"#,
                r#"{"n":2}"#,
                r#"{"n":3}"#,
                r#"{"n":4}"#
            ]
        );
    }

    /// The direct path has no channel in front of the sink, so a burst far
    /// larger than the channel loses nothing and no receiver ever lags.
    #[test]
    fn publish_sync_loses_nothing_under_load_and_never_lags_a_receiver() {
        let bus = EventBus::new();
        let mut rx = bus.subscribe();
        let seen = recording_sink(&bus);
        let burst = CAPACITY * 8;
        for n in 0..burst {
            bus.publish_sync(EventName::Live, json!({ "n": n }))
                .unwrap();
        }
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), burst);
        for (n, (name, payload)) in seen.iter().enumerate() {
            assert_eq!(*name, EventName::Live);
            assert_eq!(payload, &format!(r#"{{"n":{n}}}"#));
        }
        assert!(
            matches!(rx.try_recv(), Err(TryRecvError::Empty)),
            "the sink path must not put anything on the lossy channel"
        );
    }

    /// The queued path is untouched by the sink: the storage events still go to
    /// the forwarder's receiver and never to the sink.
    #[test]
    fn publish_stays_on_the_channel_when_a_sink_is_installed() {
        let bus = EventBus::new();
        let mut rx = bus.subscribe();
        let seen = recording_sink(&bus);
        bus.publish(
            EventName::AppStorageChanged,
            json!({ "key": "uiTheme_v1", "value": "oled", "sourceId": "backend" }),
        )
        .unwrap();
        assert!(seen.lock().unwrap().is_empty());
        assert_eq!(
            rx.try_recv().unwrap().name,
            EventName::AppStorageChanged,
            "the storage event must still reach the forwarder"
        );
    }

    #[test]
    fn publish_sync_without_a_sink_falls_back_to_the_channel() {
        let bus = EventBus::new();
        let mut rx = bus.subscribe();
        bus.publish_sync(EventName::Locale, json!({ "locale": "de_DE" }))
            .unwrap();
        let event = rx.try_recv().unwrap();
        assert_eq!(event.name, EventName::Locale);
        assert_eq!(event.payload.get(), r#"{"locale":"de_DE"}"#);
    }

    #[test]
    fn a_second_sink_is_refused() {
        let bus = EventBus::new();
        let seen = recording_sink(&bus);
        assert!(bus.set_sink(|_| Ok(())).is_err());
        bus.publish_sync(EventName::Status, json!("x")).unwrap();
        assert_eq!(seen.lock().unwrap().len(), 1, "the first sink stays");
    }

    /// Concurrent publishers: the sink is never entered twice at once (one
    /// total order for every consumer), nothing is lost, and each thread's own
    /// events keep their order.
    #[test]
    fn concurrent_publishers_are_serialized_and_keep_their_own_order() {
        use std::sync::atomic::{AtomicBool, Ordering};
        const THREADS: usize = 4;
        const EACH: usize = 400;
        let bus = Arc::new(EventBus::new());
        let busy = Arc::new(AtomicBool::new(false));
        let overlapped = Arc::new(AtomicBool::new(false));
        let seen: Seen = Arc::default();
        {
            let (busy, overlapped, seen) = (busy.clone(), overlapped.clone(), seen.clone());
            bus.set_sink(move |event| {
                if busy.swap(true, Ordering::SeqCst) {
                    overlapped.store(true, Ordering::SeqCst);
                }
                seen.lock()
                    .unwrap()
                    .push((event.name, event.payload.get().to_owned()));
                std::thread::yield_now();
                busy.store(false, Ordering::SeqCst);
                Ok(())
            })
            .unwrap();
        }
        let workers: Vec<_> = (0..THREADS)
            .map(|thread| {
                let bus = Arc::clone(&bus);
                std::thread::spawn(move || {
                    for n in 0..EACH {
                        bus.publish_sync(EventName::Live, json!({ "t": thread, "n": n }))
                            .unwrap();
                    }
                })
            })
            .collect();
        for worker in workers {
            worker.join().unwrap();
        }
        assert!(
            !overlapped.load(Ordering::SeqCst),
            "two publishes ran in the sink at the same time"
        );
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), THREADS * EACH);
        for thread in 0..THREADS {
            let own: Vec<usize> = seen
                .iter()
                .filter_map(|(_, payload)| {
                    let value: serde_json::Value = serde_json::from_str(payload).unwrap();
                    (value["t"] == thread).then(|| value["n"].as_u64().unwrap() as usize)
                })
                .collect();
            assert_eq!(own, (0..EACH).collect::<Vec<_>>(), "thread {thread}");
        }
    }

    /// A listener that publishes while the sink delivers must not wait for the
    /// gate its own thread holds. The publish runs on a worker thread, so a
    /// deadlock fails the test through the timeout instead of hanging it.
    #[test]
    fn a_publish_from_inside_the_sink_is_delivered_inline_and_does_not_deadlock() {
        let bus = Arc::new(EventBus::new());
        let seen: Seen = Arc::default();
        {
            let (inner_bus, log) = (Arc::clone(&bus), Arc::clone(&seen));
            bus.set_sink(move |event| {
                let payload = event.payload.get().to_owned();
                log.lock().unwrap().push((event.name, payload.clone()));
                if payload == r#""outer""# {
                    inner_bus
                        .publish_sync(EventName::Status, json!("nested"))
                        .unwrap();
                    log.lock()
                        .unwrap()
                        .push((EventName::Status, "after-nested".to_owned()));
                }
                Ok(())
            })
            .unwrap();
        }
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let worker_bus = Arc::clone(&bus);
        std::thread::spawn(move || {
            worker_bus
                .publish_sync(EventName::Status, json!("outer"))
                .unwrap();
            // A later publish proves the gate was released again.
            worker_bus
                .publish_sync(EventName::Status, json!("later"))
                .unwrap();
            let _ = done_tx.send(());
        });
        done_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("a nested publish_sync deadlocked on its own gate");
        let payloads: Vec<_> = seen.lock().unwrap().iter().map(|e| e.1.clone()).collect();
        assert_eq!(
            payloads,
            [r#""outer""#, r#""nested""#, "after-nested", r#""later""#]
        );
    }
}
