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

/// One observed step of the chain. Both writes use the same command, so the
/// step carries what tells them apart: the stored value for an invoke, the
/// ticket's label for a confirm.
#[derive(Debug, Clone, PartialEq)]
enum Step {
    Invoke(&'static str, Value),
    Confirm(&'static str),
}

/// The test's observation of the chain, one entry per step.
type Log = Arc<Mutex<Vec<Step>>>;

/// A host whose answers are released by the test, one gate per write, so the
/// order the chain sends them in is observable while an answer is pending.
/// It also stores what a successful write persisted, like the database would.
struct GateHost {
    log: Log,
    gates: Gates,
    persisted: Arc<Mutex<Option<Value>>>,
}

impl WriteHost for GateHost {
    fn invoke(
        &self,
        command: &'static str,
        args: Value,
    ) -> Pin<Box<dyn Future<Output = Result<Value, String>> + Send>> {
        let receiver = self.gates.lock().expect("gates mutex poisoned").remove(0);
        let value = args.get("value").cloned().unwrap_or(Value::Null);
        self.log
            .lock()
            .expect("log mutex poisoned")
            .push(Step::Invoke(command, value.clone()));
        let persisted = Arc::clone(&self.persisted);
        Box::pin(async move {
            let answer = match receiver.await {
                Ok(answer) => answer,
                Err(_) => Err("gate dropped".to_owned()),
            };
            if answer.is_ok() {
                *persisted.lock().expect("persisted mutex poisoned") = Some(value);
            }
            answer
        })
    }
}

/// The shared store of the confirm callback, recording each confirm under the
/// label of the ticket it settled, in the same log the host writes into.
fn confirm_into(
    store: Arc<Mutex<PrefStore>>,
    log: Log,
    labels: Vec<(WriteTicket, &'static str)>,
) -> impl Fn(&WriteTicket, &Result<Value, String>) {
    move |ticket, outcome| {
        let mut prefs = store.lock().expect("store mutex poisoned");
        match outcome {
            Ok(_) => prefs.write_succeeded(ticket),
            Err(_) => {
                prefs.write_failed(ticket);
            }
        }
        let label = labels
            .iter()
            .find(|(known, _)| known == ticket)
            .map_or("unknown ticket", |(_, label)| *label);
        log.lock()
            .expect("log mutex poisoned")
            .push(Step::Confirm(label));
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
    let persisted = Arc::new(Mutex::new(None));
    let (gate_one, gate_two) = (oneshot::channel(), oneshot::channel());
    let host = Arc::new(GateHost {
        log: Arc::clone(&log),
        gates: Arc::new(Mutex::new(vec![gate_one.1, gate_two.1])),
        persisted: Arc::clone(&persisted),
    });

    let (chain, receiver) = WriteChain::new();
    let (write_one, write_two, first, second) = queued_writes(&store);
    let labels = vec![
        (write_one.ticket.clone(), "first"),
        (write_two.ticket.clone(), "second"),
    ];
    let confirm = confirm_into(Arc::clone(&store), Arc::clone(&log), labels);
    let first_invoke = Step::Invoke("storage_set", Value::String(first.to_string()));
    let second_invoke = Step::Invoke("storage_set", Value::String(second.to_string()));
    // Both writes are queued before any answer arrives — the race the review
    // flagged: two spawned invokes could persist in either order.
    assert!(chain.push(write_one).is_ok(), "the chain is live");
    assert!(chain.push(write_two).is_ok(), "the chain is live");
    tokio::spawn(WriteChain::run(receiver, host, confirm));

    // While the first answer is pending, only the FIRST position is out; the
    // second write waits in the queue instead of racing ahead.
    wait_for_log(&log, 1).await;
    assert_eq!(
        log.lock().expect("log mutex poisoned").clone(),
        vec![first_invoke.clone()],
        "only the first position is out while its answer is pending"
    );

    // Releasing the first answer must confirm the first ticket BEFORE the
    // second position leaves: exactly the serialized chain of ui/storage.js.
    gate_one
        .0
        .send(Ok(Value::Null))
        .expect("the first gate is open");
    wait_for_log(&log, 3).await;
    assert_eq!(
        log.lock().unwrap().clone(),
        vec![
            first_invoke.clone(),
            Step::Confirm("first"),
            second_invoke.clone()
        ],
        "first position, its confirm, then the second position — never reordered"
    );

    // The second answer settles the second ticket.
    gate_two
        .0
        .send(Ok(Value::Null))
        .expect("the second gate is open");
    wait_for_log(&log, 4).await;
    assert_eq!(
        log.lock().unwrap().clone(),
        vec![
            first_invoke,
            Step::Confirm("first"),
            second_invoke,
            Step::Confirm("second")
        ]
    );
    // The storing fake holds what the host persisted last: the newer map.
    assert_eq!(
        persisted.lock().unwrap().clone(),
        Some(Value::String(second.to_string())),
        "the newest position is the one the database keeps"
    );
}

#[tokio::test]
async fn a_failed_write_rolls_back_when_no_newer_write_is_pending() {
    let store = Arc::new(Mutex::new(PrefStore::new("overlay")));
    let log = Arc::new(Mutex::new(Vec::new()));
    let persisted = Arc::new(Mutex::new(None));
    let (gate_sender, gate_receiver) = oneshot::channel();
    let host = Arc::new(GateHost {
        log: Arc::clone(&log),
        gates: Arc::new(Mutex::new(vec![gate_receiver])),
        persisted: Arc::clone(&persisted),
    });

    let (chain, receiver) = WriteChain::new();
    let mutation = store
        .lock()
        .expect("store mutex poisoned")
        .set_item("overlayPanelPos_v1", r#"{"panel":{"x":1.0,"y":2.0}}"#)
        .expect("the write queues");
    let confirm = confirm_into(
        Arc::clone(&store),
        Arc::clone(&log),
        vec![(mutation.ticket.clone(), "only")],
    );
    assert!(chain
        .push(QueuedWrite {
            command: mutation.write.command(),
            args: match &mutation.write {
                companion_core::prefs::WriteCommand::Set { key, value } => {
                    json!({ "key": key, "value": value, "sourceId": "overlay" })
                }
                companion_core::prefs::WriteCommand::Remove { key } => {
                    json!({ "key": key, "sourceId": "overlay" })
                }
            },
            ticket: mutation.ticket,
        })
        .is_ok());
    tokio::spawn(WriteChain::run(receiver, host, confirm));

    // The host rejects the write: the optimistic value rolls back and the
    // failure is recorded, like the JS write queue.
    gate_sender
        .send(Err("storage failed".to_owned()))
        .expect("the gate is open");
    wait_for_log(&log, 2).await;
    assert_eq!(
        log.lock().unwrap().last(),
        Some(&Step::Confirm("only")),
        "the rejected write still settles its own ticket"
    );
    assert_eq!(
        persisted.lock().unwrap().clone(),
        None,
        "a rejected write persists nothing"
    );
    let mut prefs = store.lock().unwrap();
    assert_eq!(
        prefs.get("overlayPanelPos_v1"),
        None,
        "the failed write rolls back to the issue-time value"
    );
    assert_eq!(prefs.take_write_errors(), vec!["overlayPanelPos_v1"]);
}

#[test]
fn a_push_to_a_dropped_chain_returns_the_write_for_settlement() {
    let store = Arc::new(Mutex::new(PrefStore::new("overlay")));
    let (chain, receiver) = WriteChain::new();
    drop(receiver);
    let mutation = store
        .lock()
        .expect("store mutex poisoned")
        .set_item("overlayPanelPos_v1", r#"{"panel":{"x":1.0,"y":2.0}}"#)
        .expect("the write queues");
    let ticket = mutation.ticket.clone();
    let returned = chain
        .push(QueuedWrite {
            command: mutation.write.command(),
            args: json!({}),
            ticket: mutation.ticket,
        })
        .expect_err("a dropped chain cannot take the write");
    assert_eq!(returned.ticket, ticket);
    // The caller settles the returned ticket, as the shell does: the
    // optimistic value rolls back instead of standing unconfirmed.
    store
        .lock()
        .expect("store mutex poisoned")
        .write_failed(&returned.ticket);
    let mut prefs = store.lock().expect("store mutex poisoned");
    assert_eq!(
        prefs.get("overlayPanelPos_v1"),
        None,
        "the unsettled write rolls back"
    );
    assert_eq!(prefs.take_write_errors(), vec!["overlayPanelPos_v1"]);
}

/// The chain sends the command names the core store hands it as plain
/// strings, because companion-core cannot depend on companion-ipc; they must
/// be the wire names the host registers.
#[test]
fn the_store_writes_use_the_ipc_command_names() {
    use companion_core::prefs::WriteCommand;
    use companion_ipc::CommandName;

    let set = WriteCommand::Set {
        key: "timers_v1".to_owned(),
        value: "1".to_owned(),
    };
    let remove = WriteCommand::Remove {
        key: "timers_v1".to_owned(),
    };
    assert_eq!(set.command(), CommandName::StorageSet.as_str());
    assert_eq!(remove.command(), CommandName::StorageRemove.as_str());
}
