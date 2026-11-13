//! Oracle for the shell's storage write chain (ui/storage.js:133-160):
//! writes leave one at a time, in issue order, and the next one goes out
//! only after the previous answer settled its ticket.
//!
//! Two drags in quick succession would otherwise race their `storage_set`
//! invokes (each spawn reorders freely), and the database could keep the
//! older map while the surface shows the newer one.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use companion_core::prefs::{PrefStore, WriteTicket};
use companion_overlay::writes::{QueuedWrite, WriteChain, WriteHost};
use serde_json::{json, Value};
use tokio::sync::oneshot;

/// The gate answers of the fake host: one per queued write, released by the
/// test.
type Gates = Arc<Mutex<Vec<oneshot::Receiver<Result<Value, String>>>>>;

/// The test's observation of the chain, one entry per step.
type Log = Arc<Mutex<Vec<&'static str>>>;

/// A host whose answers are released by the test, one gate per write, so the
/// order the chain sends them in is observable while an answer is pending.
struct GateHost {
    log: Log,
    gates: Gates,
}

impl WriteHost for GateHost {
    fn invoke(
        &self,
        command: &'static str,
        _args: Value,
    ) -> Pin<Box<dyn Future<Output = Result<Value, String>> + Send>> {
        let receiver = self.gates.lock().expect("gates mutex poisoned").remove(0);
        self.log.lock().expect("log mutex poisoned").push(command);
        Box::pin(async move {
            match receiver.await {
                Ok(answer) => answer,
                Err(_) => Err("gate dropped".to_owned()),
            }
        })
    }
}

/// The shared store of the confirm callback, recording the confirm order in
/// the same log the host writes into.
fn confirm_into(
    store: Arc<Mutex<PrefStore>>,
    log: Log,
) -> impl Fn(&WriteTicket, &Result<Value, String>) {
    move |ticket, outcome| {
        let mut prefs = store.lock().expect("store mutex poisoned");
        match outcome {
            Ok(_) => prefs.write_succeeded(ticket),
            Err(_) => {
                prefs.write_failed(ticket);
            }
        }
        log.lock().expect("log mutex poisoned").push("confirm");
    }
}

/// Two position writes with real tickets, the shape two consecutive drags
/// produce.
fn queued_writes(store: &Arc<Mutex<PrefStore>>) -> (QueuedWrite, QueuedWrite, Value, Value) {
    let first = json!({ "panel": { "x": 10.0, "y": 20.0 } });
    let second = json!({ "panel": { "x": 30.0, "y": 40.0 } });
    let mut prefs = store.lock().expect("store mutex poisoned");
    let mutation_one = prefs
        .set_item("overlayPanelPos_v1", &first.to_string())
        .expect("the first write queues");
    let mutation_two = prefs
        .set_item("overlayPanelPos_v1", &second.to_string())
        .expect("the second write queues");
    let build = |mutation: companion_core::prefs::Mutation| QueuedWrite {
        command: mutation.write.command(),
        args: match &mutation.write {
            companion_core::prefs::WriteCommand::Set { key, value } => json!({
                "key": key, "value": value, "sourceId": "overlay",
            }),
            companion_core::prefs::WriteCommand::Remove { key } => {
                json!({ "key": key, "sourceId": "overlay" })
            }
        },
        ticket: mutation.ticket,
    };
    (build(mutation_one), build(mutation_two), first, second)
}

/// Waits until the log reaches `at_least` entries, failing loudly instead of
/// hanging when the chain stalls.
async fn wait_for_log(log: &Log, at_least: usize) {
    let deadline = tokio::time::Instant::now() + Duration::from_millis(500);
    loop {
        let length = log.lock().expect("log mutex poisoned").len();
        if length >= at_least {
            return;
        }
        if tokio::time::Instant::now() >= deadline {
            panic!(
                "the log never reached {at_least} entries: {:?}",
                log.lock().expect("log mutex poisoned")
            );
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

#[tokio::test]
async fn two_pending_writes_settle_in_issue_order() {
    let store = Arc::new(Mutex::new(PrefStore::new("overlay")));
    let log = Arc::new(Mutex::new(Vec::new()));
    let (gate_one, gate_two) = (oneshot::channel(), oneshot::channel());
    let host = Arc::new(GateHost {
        log: Arc::clone(&log),
        gates: Arc::new(Mutex::new(vec![gate_one.1, gate_two.1])),
    });
    let confirm = confirm_into(Arc::clone(&store), Arc::clone(&log));

    let (chain, receiver) = WriteChain::new();
    let (write_one, write_two, _first, second) = queued_writes(&store);
    // Both writes are queued before any answer arrives — the race the review
    // flagged: two spawned invokes could persist in either order.
    chain.push(write_one);
    chain.push(write_two);
    tokio::spawn(WriteChain::run(receiver, host, confirm));

    // While the first answer is pending, the second write must wait in the
    // queue, not race ahead.
    wait_for_log(&log, 1).await;
    assert_eq!(
        log.lock().expect("log mutex poisoned").len(),
        1,
        "only the first write is out while its answer is pending"
    );

    // Releasing the first answer must confirm it BEFORE the second write
    // leaves: exactly the serialized chain of ui/storage.js.
    gate_one
        .0
        .send(Ok(Value::Null))
        .expect("the first gate is open");
    wait_for_log(&log, 3).await;
    assert_eq!(
        log.lock().unwrap().clone(),
        vec!["storage_set", "confirm", "storage_set"],
        "confirm of write one, then write two — never reordered"
    );

    // And the second answer settles the whole queue.
    gate_two
        .0
        .send(Ok(Value::Null))
        .expect("the second gate is open");
    wait_for_log(&log, 4).await;
    assert_eq!(
        log.lock().unwrap().clone(),
        vec!["storage_set", "confirm", "storage_set", "confirm"]
    );
    assert_eq!(
        store.lock().unwrap().get("overlayPanelPos_v1"),
        Some(second.to_string().as_str()),
        "the newest position is the one the database keeps"
    );
}

#[tokio::test]
async fn a_failed_write_rolls_back_when_no_newer_write_is_pending() {
    let store = Arc::new(Mutex::new(PrefStore::new("overlay")));
    let log = Arc::new(Mutex::new(Vec::new()));
    let (gate_sender, gate_receiver) = oneshot::channel();
    let host = Arc::new(GateHost {
        log: Arc::clone(&log),
        gates: Arc::new(Mutex::new(vec![gate_receiver])),
    });
    let confirm = confirm_into(Arc::clone(&store), Arc::clone(&log));

    let (chain, receiver) = WriteChain::new();
    {
        let mut prefs = store.lock().expect("store mutex poisoned");
        let mutation = prefs
            .set_item("overlayPanelPos_v1", r#"{"panel":{"x":1.0,"y":2.0}}"#)
            .expect("the write queues");
        chain.push(QueuedWrite {
            command: mutation.write.command(),
            args: json!({ "key": "overlayPanelPos_v1" }),
            ticket: mutation.ticket,
        });
    }
    tokio::spawn(WriteChain::run(receiver, host, confirm));

    // The host rejects the write: the optimistic value rolls back and the
    // failure is recorded, like the JS write queue.
    gate_sender
        .send(Err("storage failed".to_owned()))
        .expect("the gate is open");
    wait_for_log(&log, 2).await;
    let mut prefs = store.lock().unwrap();
    assert_eq!(
        prefs.get("overlayPanelPos_v1"),
        None,
        "the failed write rolls back to the issue-time value"
    );
    assert_eq!(prefs.take_write_errors(), vec!["overlayPanelPos_v1"]);
}
