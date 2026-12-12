//! The shell's storage write queue: one global FIFO chain for every local
//! mutation, whichever tab or bridge raised it.
//!
//! Every local mutation leaves as one `storage_set`/`storage_remove`
//! invoke. The queue chains them all on one sequence (not one chain per
//! key): the next write leaves only after the answer to the previous one
//! settled its ticket, and a failed write does not break the chain.
//! `companion_core::prefs` relies on
//! exactly that ("completion order per key is issue order"); without it an
//! older full `builds_v2` snapshot could be the one the database keeps while
//! the surface shows the newer one.
//!
//! The queue holds no component state and is drained by a task on the app's
//! root scope, so a handler that removes its own row in the same update still
//! gets its write out. The host call, the settlement and the executor are
//! injected, which lets the order run natively against a fake host.

use std::any::Any;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::future::Future;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Poll, Waker};

use companion_core::prefs::WriteTicket;
use companion_ipc::CommandName;
use companion_ipc::STORAGE_CONFLICT_PREFIX;
use serde_json::Value;

pub(crate) type LocalBoxFuture<T> = Pin<Box<dyn Future<Output = T>>>;

/// The host call one write makes.
pub(crate) type SendWrite = Rc<dyn Fn(CommandName, Value) -> LocalBoxFuture<Result<Value, String>>>;

/// Settles one write once the host answered: confirms the ticket or rolls the
/// visible value back.
pub(crate) type SettleWrite = Rc<dyn Fn(&WriteTicket, CommandName, Result<Value, String>)>;

/// The executor the drain task runs on. It must outlive any component.
pub(crate) type SpawnTask = Rc<dyn Fn(LocalBoxFuture<()>)>;

/// One write waiting for its turn.
struct QueuedWrite {
    command: CommandName,
    args: Value,
    ticket: WriteTicket,
    /// The write's place in the queue's issue order, recorded with a failure
    /// so a flusher can be told its own writes apart (`take_failures_since`).
    position: u64,
}

/// How many failures the queue remembers for a flusher that never read them.
/// Failures are rare (a healthy store has none), but a page that flushes once
/// and a backend that keeps refusing must not grow the record without bound.
const FAILURE_LOG_CAP: usize = 64;

struct Inner {
    waiting: VecDeque<QueuedWrite>,
    /// True while a drain task is alive. [`DrainGuard`] clears it however the
    /// task ends, in the same synchronous step in which it finds the queue
    /// empty, so a push never misses a drain.
    draining: bool,
    /// How many writes were pushed, and how many of them were answered or
    /// abandoned: the two counters `settled()` compares.
    issued: u64,
    settled: u64,
    /// The failed writes by issue position and key, in failure order. A
    /// flusher takes the entries from its own position on, so one surface's
    /// rollback never travels in another surface's answer.
    failures: Vec<(u64, String)>,
    /// The writes another writer won (the exact `storage-conflict: <key>`
    /// answer), by issue position and key. A conflict is no failure: the
    /// settlement rolled the ticket back without a storage warning, and the
    /// writer reads this record to show its conflict notice instead.
    conflicts: Vec<(u64, String)>,
    /// The tasks that wait for a write to settle.
    waiters: Vec<Waker>,
    send: SendWrite,
    settle: SettleWrite,
    spawn: SpawnTask,
}

/// The shared FIFO of storage writes. Clones share one queue.
#[derive(Clone)]
pub(crate) struct WriteQueue {
    inner: Rc<RefCell<Inner>>,
}

impl WriteQueue {
    pub(crate) fn new(send: SendWrite, settle: SettleWrite, spawn: SpawnTask) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                waiting: VecDeque::new(),
                draining: false,
                issued: 0,
                settled: 0,
                failures: Vec::new(),
                conflicts: Vec::new(),
                waiters: Vec::new(),
                send,
                settle,
                spawn,
            })),
        }
    }

    /// Queues one write; issue order is send order. Starts the drain task
    /// when none is running.
    pub(crate) fn push(&self, command: CommandName, args: Value, ticket: WriteTicket) {
        let guard = {
            let mut inner = self.inner.borrow_mut();
            let position = inner.issued;
            inner.issued += 1;
            inner.waiting.push_back(QueuedWrite {
                command,
                args,
                ticket,
                position,
            });
            if std::mem::replace(&mut inner.draining, true) {
                return;
            }
            // Made in the same step that raised the flag, and moved into the
            // future below: whoever drops that future, polled or not, releases
            // the flag.
            DrainGuard {
                inner: self.inner.clone(),
                taken: None,
            }
        };
        let spawn = self.inner.borrow().spawn.clone();
        spawn(Box::pin(drain(guard)));
    }

    /// The issue position the next write will get. A flusher takes it before
    /// its own write and asks [`Self::take_failures_since`] for the report.
    pub(crate) fn issued(&self) -> u64 {
        self.inner.borrow().issued
    }

    /// The keys of the writes from `position` on that failed, in failure
    /// order, removed from the record. The caller's own position is the one it
    /// read before its write, so a rollback of a write issued earlier belongs
    /// to the surface that issued it.
    pub(crate) fn take_failures_since(&self, position: u64) -> Vec<String> {
        let mut inner = self.inner.borrow_mut();
        let mut failed = Vec::new();
        inner.failures.retain(|(at, key)| {
            if *at < position {
                true
            } else {
                failed.push(key.clone());
                false
            }
        });
        failed
    }

    /// The keys of the writes from `position` on that another writer won,
    /// in answer order, removed from the record. Same taking discipline as
    /// [`Self::take_failures_since`]: the caller's own position is the one
    /// it read before its write.
    pub(crate) fn take_conflicts_since(&self, position: u64) -> Vec<String> {
        let mut inner = self.inner.borrow_mut();
        let mut conflicted = Vec::new();
        inner.conflicts.retain(|(at, key)| {
            if *at < position {
                true
            } else {
                conflicted.push(key.clone());
                false
            }
        });
        conflicted
    }

    /// `AppStorage.flush()`: resolves once every write pushed before the call
    /// was answered, whether it succeeded or not. Writes pushed later do not
    /// hold it back.
    /// Which writes failed is the store's record (`take_write_errors`).
    pub(crate) fn settled(&self) -> impl Future<Output = ()> {
        let inner = self.inner.clone();
        let target = inner.borrow().issued;
        std::future::poll_fn(move |cx| {
            let mut inner = inner.borrow_mut();
            if inner.settled >= target {
                return Poll::Ready(());
            }
            // A task polled again before any settlement keeps the one entry
            // that already wakes it; a second copy would only wake it twice.
            if !inner
                .waiters
                .iter()
                .any(|waiter| waiter.will_wake(cx.waker()))
            {
                inner.waiters.push(cx.waker().clone());
            }
            Poll::Pending
        })
    }
}

/// Remembers a conflicted write under its issue position, capped like the
/// failure record so a record no flusher read cannot grow without bound.
fn record_conflict(inner: &Rc<RefCell<Inner>>, position: u64, key: &str) {
    let mut inner = inner.borrow_mut();
    if inner.conflicts.len() >= FAILURE_LOG_CAP {
        inner.conflicts.remove(0);
    }
    inner.conflicts.push((position, key.to_owned()));
}

/// Remembers a failed write under its issue position, capped so a record no
/// flusher read cannot grow without bound.
fn record_failure(inner: &Rc<RefCell<Inner>>, position: u64, key: &str) {
    let mut inner = inner.borrow_mut();
    if inner.failures.len() >= FAILURE_LOG_CAP {
        inner.failures.remove(0);
    }
    inner.failures.push((position, key.to_owned()));
}

/// One more write is settled: wake the tasks that wait for the count.
fn note_settled(inner: &Rc<RefCell<Inner>>) {
    let waiters = {
        let mut inner = inner.borrow_mut();
        inner.settled += 1;
        std::mem::take(&mut inner.waiters)
    };
    for waiter in waiters {
        waiter.wake();
    }
}

/// What a write that was sent but never answered settles with.
const ABANDONED: &str = "the write was abandoned before the host answered";

/// Ties the flag of the queue to the life of the drain future, which owns the
/// guard from the moment it exists. However the future ends (the queue ran
/// empty, the executor dropped it while a write was on the way, the executor
/// dropped it before the first poll) the queue accepts the next drain and no
/// taken write stays open: a flag that stayed set would keep every later push
/// waiting for a drain that is gone.
///
/// A dropped drain cannot continue by itself. The guard starts no successor
/// on purpose: Dioxus drops the tasks of a torn-down virtual dom while it
/// holds the task list borrowed, so a spawn from a destructor would panic
/// there. The writes still waiting stay queued, and the next push starts the
/// drain that sends them, in order. A panic or an error inside one write is a
/// different case and never gets this far: [`drain`] catches it per write and
/// goes on, so the writes behind it follow in order.
struct DrainGuard {
    inner: Rc<RefCell<Inner>>,
    /// The write taken from the queue whose settlement has not begun, with its
    /// issue position for the failure record.
    taken: Option<(WriteTicket, CommandName, u64)>,
}

impl DrainGuard {
    /// The next write with the callbacks it needs, or `None` when the queue
    /// ran empty. No borrow outlives this call.
    fn next_write(&self) -> Option<(QueuedWrite, SendWrite, SettleWrite)> {
        let mut queue = self.inner.borrow_mut();
        let write = queue.waiting.pop_front()?;
        Some((write, queue.send.clone(), queue.settle.clone()))
    }

    /// Settles the taken write once: runs its settlement, records it when it
    /// failed and wakes the tasks that wait for the count. The write is taken
    /// out before the settlement runs, so a panic in it cannot make the
    /// guard settle the same write a second time. The failure record reads
    /// the key from the ticket still in hand, so a successful write pays no
    /// key copy.
    fn finish_taken(&mut self, settle: &SettleWrite, outcome: Result<Value, String>) {
        let Some((ticket, command, position)) = self.taken.take() else {
            return;
        };
        // A guarded write another writer won answers with the exact
        // conflict text for its key: that is no failure (the settlement
        // rolled the ticket back without a warning), so it lands in the
        // conflict record the writer flushes instead.
        let conflicted = matches!(&outcome, Err(error)
            if error == &format!("{STORAGE_CONFLICT_PREFIX}{}", ticket.key()));
        let failed = outcome.is_err() && !conflicted;
        // The panic hook has reported it already; the next write must
        // not wait for it.
        let _ = catch_unwind(AssertUnwindSafe(|| settle(&ticket, command, outcome)));
        if conflicted {
            record_conflict(&self.inner, position, ticket.key());
        } else if failed {
            record_failure(&self.inner, position, ticket.key());
        }
        note_settled(&self.inner);
    }
}

impl Drop for DrainGuard {
    fn drop(&mut self) {
        if self.taken.is_some() {
            // The settlement in use at the drop: a test may have swapped it
            // in. `finish_taken` catches its panic, as a second panic while
            // unwinding would abort the process.
            let settle = self.inner.borrow().settle.clone();
            self.finish_taken(&settle, Err(ABANDONED.to_owned()));
        }
        // Last, so that a push made by the settlement above only queues: it
        // must not start a drain from inside a destructor.
        self.inner.borrow_mut().draining = false;
    }
}

fn describe_panic(payload: Box<dyn Any + Send>) -> String {
    let message = payload
        .downcast_ref::<&str>()
        .map(|message| (*message).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "no message".to_owned());
    format!("the host call panicked: {message}")
}

/// One host call whose panic, from the call itself or from any poll of its
/// future, becomes a failed answer instead of ending the drain.
async fn send_isolated(
    send: &SendWrite,
    command: CommandName,
    args: Value,
) -> Result<Value, String> {
    let mut call = match catch_unwind(AssertUnwindSafe(|| send(command, args))) {
        Ok(call) => call,
        Err(panic) => return Err(describe_panic(panic)),
    };
    std::future::poll_fn(move |cx| {
        match catch_unwind(AssertUnwindSafe(|| call.as_mut().poll(cx))) {
            Ok(poll) => poll,
            // The future is dropped without another poll once it answered.
            Err(panic) => Poll::Ready(Err(describe_panic(panic))),
        }
    })
    .await
}

/// Sends the queued writes one by one until the queue is empty. No borrow of
/// the queue lives across an await or a callback, so settling a write may
/// push the next one. Each write runs isolated: a failed answer, a panic in
/// the host call or a panic in the settlement ends that write only, and the
/// writes behind it follow in order without another push.
async fn drain(mut guard: DrainGuard) {
    // The queue is empty when this returns, and the guard clears the flag in
    // that same synchronous step.
    while let Some((write, send, settle)) = guard.next_write() {
        guard.taken = Some((write.ticket, write.command, write.position));
        let outcome = send_isolated(&send, write.command, write.args).await;
        guard.finish_taken(&settle, outcome);
    }
}

#[cfg(test)]
mod tests {
    use std::task::{Context, Waker};

    use companion_core::prefs::PrefStore;
    use serde_json::json;

    use super::*;

    /// What the fake host does with a write it receives.
    #[derive(Clone, Copy)]
    enum Host {
        /// Never answers.
        Hang,
        Answer,
        /// Answers with an error.
        Reject,
        /// Answers with the exact storage-conflict text for the write's key.
        Conflict,
        /// The send call itself panics.
        PanicOnCall,
        /// The call returns a future that panics when polled.
        PanicOnPoll,
    }

    /// The settlements the queue reported, in order.
    type Settled = Vec<(WriteTicket, Result<Value, String>)>;

    /// A queue over a fake host and an executor the test steps by hand.
    struct Rig {
        queue: WriteQueue,
        /// One entry per write the host receives; `Answer` once it runs dry.
        script: Rc<RefCell<VecDeque<Host>>>,
        settle_panics: Rc<RefCell<VecDeque<bool>>>,
        sent: Rc<RefCell<Vec<String>>>,
        settled: Rc<RefCell<Settled>>,
        tasks: Rc<RefCell<Vec<LocalBoxFuture<()>>>>,
        store: RefCell<PrefStore>,
    }

    impl Rig {
        fn new() -> Self {
            let script: Rc<RefCell<VecDeque<Host>>> = Rc::default();
            let settle_panics: Rc<RefCell<VecDeque<bool>>> = Rc::default();
            let sent = Rc::new(RefCell::new(Vec::new()));
            let settled = Rc::new(RefCell::new(Vec::new()));
            let tasks = Rc::new(RefCell::new(Vec::new()));
            let send: SendWrite = {
                let (script, sent) = (script.clone(), sent.clone());
                Rc::new(move |_, args| {
                    let key = args["key"].as_str().expect("a key").to_owned();
                    sent.borrow_mut().push(key.clone());
                    let host = script.borrow_mut().pop_front().unwrap_or(Host::Answer);
                    match host {
                        Host::Hang => Box::pin(std::future::pending()),
                        Host::Answer => Box::pin(async { Ok(Value::Null) }),
                        Host::Reject => Box::pin(async { Err("rejected".to_owned()) }),
                        Host::Conflict => {
                            Box::pin(async move { Err(format!("{STORAGE_CONFLICT_PREFIX}{key}")) })
                        }
                        Host::PanicOnCall => panic!("the host call failed hard"),
                        Host::PanicOnPoll => {
                            Box::pin(async { panic!("the host future failed hard") })
                        }
                    }
                })
            };
            let settle: SettleWrite = {
                let (settled, settle_panics) = (settled.clone(), settle_panics.clone());
                Rc::new(move |ticket, _, outcome| {
                    settled.borrow_mut().push((ticket.clone(), outcome));
                    if settle_panics.borrow_mut().pop_front().unwrap_or(false) {
                        panic!("the settlement failed hard");
                    }
                })
            };
            let spawn: SpawnTask = {
                let tasks = tasks.clone();
                Rc::new(move |task| tasks.borrow_mut().push(task))
            };
            Self {
                queue: WriteQueue::new(send, settle, spawn),
                script,
                settle_panics,
                sent,
                settled,
                tasks,
                store: RefCell::new(PrefStore::new("main")),
            }
        }

        /// The host's answers to the next writes, in order.
        fn host(&self, script: impl IntoIterator<Item = Host>) {
            self.script.borrow_mut().extend(script);
        }

        /// Which of the next settlements panic, in order.
        fn settlements_panic(&self, panics: impl IntoIterator<Item = bool>) {
            self.settle_panics.borrow_mut().extend(panics);
        }

        /// Queues a write of `key` and returns its ticket.
        fn push(&self, key: &str) -> WriteTicket {
            let mutation = self
                .store
                .borrow_mut()
                .set_item(key, "v")
                .expect("the value changes");
            self.queue.push(
                CommandName::StorageSet,
                json!({ "key": key, "value": "v" }),
                mutation.ticket.clone(),
            );
            mutation.ticket
        }

        /// Takes the tasks the queue spawned so far.
        fn spawned(&self) -> Vec<LocalBoxFuture<()>> {
            std::mem::take(&mut *self.tasks.borrow_mut())
        }

        /// The one drain the queue started; polling it must finish without
        /// unwinding.
        fn run_the_drain(&self) {
            let mut tasks = self.spawned();
            assert_eq!(tasks.len(), 1, "exactly one drain was started");
            assert!(poll_once(&mut tasks[0]).is_ready());
        }

        fn sent(&self) -> Vec<String> {
            self.sent.borrow().clone()
        }

        fn settled_tickets(&self) -> Vec<WriteTicket> {
            self.settled
                .borrow()
                .iter()
                .map(|(ticket, _)| ticket.clone())
                .collect()
        }

        fn outcomes(&self) -> Vec<bool> {
            self.settled
                .borrow()
                .iter()
                .map(|(_, outcome)| outcome.is_ok())
                .collect()
        }
    }

    fn poll_once(task: &mut LocalBoxFuture<()>) -> Poll<()> {
        task.as_mut().poll(&mut Context::from_waker(Waker::noop()))
    }

    // A write that fails in any way hands over to the next one by itself.

    #[test]
    fn a_conflict_is_no_failure_but_is_reported_to_its_own_flusher() {
        let rig = Rig::new();
        rig.host([Host::Conflict, Host::Reject]);
        let before = rig.queue.issued();
        rig.push("overlayProfiles_v1");
        rig.push("mode_v1");
        rig.run_the_drain();
        // The conflicted key is not a failure; the rejected one still is.
        assert_eq!(rig.queue.take_failures_since(before), ["mode_v1"]);
        assert_eq!(
            rig.queue.take_conflicts_since(before),
            ["overlayProfiles_v1"]
        );
        // Both records were taken by their flusher's read.
        assert!(rig.queue.take_conflicts_since(before).is_empty());
        assert_eq!(rig.outcomes(), [false, false]);
    }

    #[test]
    fn a_rejected_write_lets_the_waiting_ones_follow_without_another_push() {
        let rig = Rig::new();
        rig.host([Host::Reject]);
        let tickets = [rig.push("a"), rig.push("b"), rig.push("c")];
        rig.run_the_drain();
        assert_eq!(rig.sent(), ["a", "b", "c"]);
        assert_eq!(rig.settled_tickets(), tickets);
        assert_eq!(rig.outcomes(), [false, true, true]);
    }

    #[test]
    fn a_panic_in_the_host_call_lets_the_waiting_ones_follow_without_another_push() {
        let rig = Rig::new();
        rig.host([Host::PanicOnCall]);
        let tickets = [rig.push("a"), rig.push("b"), rig.push("c")];
        rig.run_the_drain();
        assert_eq!(rig.sent(), ["a", "b", "c"]);
        assert_eq!(rig.settled_tickets(), tickets);
        assert_eq!(rig.outcomes(), [false, true, true]);
        let settled = rig.settled.borrow();
        let reason = settled[0].1.as_ref().expect_err("the panic is a failure");
        assert!(reason.contains("the host call failed hard"), "{reason}");
    }

    #[test]
    fn a_panic_while_the_host_future_runs_lets_the_waiting_ones_follow_without_another_push() {
        let rig = Rig::new();
        rig.host([Host::Answer, Host::PanicOnPoll]);
        let tickets = [rig.push("a"), rig.push("b"), rig.push("c")];
        rig.run_the_drain();
        assert_eq!(rig.sent(), ["a", "b", "c"]);
        assert_eq!(rig.settled_tickets(), tickets);
        assert_eq!(rig.outcomes(), [true, false, true]);
    }

    #[test]
    fn a_panic_in_the_settlement_settles_that_write_once_and_the_waiting_ones_follow() {
        let rig = Rig::new();
        rig.settlements_panic([true]);
        let tickets = [rig.push("a"), rig.push("b")];
        rig.run_the_drain();
        assert_eq!(rig.sent(), ["a", "b"]);
        assert_eq!(
            rig.settled_tickets(),
            tickets,
            "the settlement that panicked is not run a second time"
        );
    }

    // A drain that the executor drops cannot continue; the queue stays usable.

    #[test]
    fn a_drain_dropped_before_its_first_poll_frees_the_queue_for_the_next_push() {
        let rig = Rig::new();
        let first = rig.push("a");
        drop(rig.spawned());
        assert!(rig.settled.borrow().is_empty(), "nothing was taken yet");

        let second = rig.push("b");
        rig.run_the_drain();
        assert_eq!(rig.sent(), ["a", "b"], "the earlier write is not lost");
        assert_eq!(rig.settled_tickets(), [first, second]);
    }

    #[test]
    fn a_drain_dropped_while_a_write_is_on_the_way_settles_it_and_keeps_the_order() {
        let rig = Rig::new();
        rig.host([Host::Hang]);
        let first = rig.push("a");
        let second = rig.push("b");
        let mut drain = rig.spawned().pop().expect("the first push starts a drain");
        assert!(poll_once(&mut drain).is_pending());
        assert_eq!(rig.sent(), ["a"]);

        drop(drain);
        assert!(
            rig.spawned().is_empty(),
            "a destructor must not start a task"
        );
        let settled = rig.settled.borrow().clone();
        assert_eq!(
            settled.len(),
            1,
            "the taken write is settled, not left open"
        );
        assert_eq!(settled[0].0, first);
        assert!(settled[0].1.is_err(), "an abandoned write counts as failed");

        let third = rig.push("c");
        rig.run_the_drain();
        assert_eq!(
            rig.sent(),
            ["a", "b", "c"],
            "FIFO survives the dropped drain"
        );
        assert_eq!(rig.settled_tickets(), [first, second, third]);
    }

    #[test]
    fn a_push_made_by_the_settlement_of_an_abandoned_write_only_queues() {
        let rig = Rig::new();
        rig.host([Host::Hang]);
        rig.push("a");
        let mut drain = rig.spawned().pop().expect("the first push starts a drain");
        assert!(poll_once(&mut drain).is_pending());

        let (queue, store) = (rig.queue.clone(), RefCell::new(PrefStore::new("main")));
        let settle: SettleWrite = Rc::new(move |_, _, _| {
            let ticket = store
                .borrow_mut()
                .set_item("late", "v")
                .expect("the value changes")
                .ticket;
            queue.push(CommandName::StorageSet, json!({ "key": "late" }), ticket);
        });
        rig.queue.inner.borrow_mut().settle = settle;
        drop(drain);
        assert!(
            rig.spawned().is_empty(),
            "no task starts inside a destructor"
        );

        rig.push("next");
        rig.run_the_drain();
        assert_eq!(rig.sent(), ["a", "late", "next"]);
    }

    #[test]
    fn writes_pushed_while_a_drain_runs_join_it_and_a_finished_drain_restarts() {
        let rig = Rig::new();
        let first = rig.push("a");
        let second = rig.push("b");
        let mut tasks = rig.spawned();
        assert_eq!(tasks.len(), 1, "one drain serves both pushes");
        assert!(poll_once(&mut tasks[0]).is_ready());
        assert_eq!(rig.sent(), ["a", "b"]);
        assert_eq!(rig.settled_tickets(), [first, second]);

        rig.push("c");
        assert_eq!(rig.spawned().len(), 1, "an idle queue starts a new drain");
    }

    // `settled()` is the Rust twin of `AppStorage.flush()`: it resolves once
    // every write issued before the call has been answered.

    fn ready(future: &mut LocalBoxFuture<()>) -> bool {
        poll_once(future).is_ready()
    }

    #[test]
    fn settled_is_ready_at_once_while_nothing_is_queued() {
        let rig = Rig::new();
        let mut settled: LocalBoxFuture<()> = Box::pin(rig.queue.settled());
        assert!(ready(&mut settled));
    }

    #[test]
    fn settled_waits_for_the_writes_issued_before_the_call_and_for_no_later_one() {
        let rig = Rig::new();
        rig.host([Host::Answer, Host::Hang]);
        rig.push("a");
        let mut settled: LocalBoxFuture<()> = Box::pin(rig.queue.settled());
        assert!(!ready(&mut settled), "the first write is still queued");
        rig.push("b");
        let mut tasks = rig.spawned();
        assert_eq!(tasks.len(), 1);
        assert!(!ready(&mut tasks[0]), "the second write never answers");
        assert_eq!(rig.sent(), ["a", "b"]);
        assert!(
            ready(&mut settled),
            "the call only covers the write issued before it"
        );
    }

    #[test]
    fn settled_counts_a_rejected_write_as_answered() {
        let rig = Rig::new();
        rig.host([Host::Reject]);
        rig.push("a");
        let mut settled: LocalBoxFuture<()> = Box::pin(rig.queue.settled());
        assert!(!ready(&mut settled));
        rig.run_the_drain();
        assert!(ready(&mut settled));
        assert_eq!(rig.outcomes(), [false]);
    }

    #[test]
    fn settled_wakes_the_task_that_waits_for_it() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;
        use std::task::Wake;

        struct Flag(AtomicBool);
        impl Wake for Flag {
            fn wake(self: Arc<Self>) {
                self.0.store(true, Ordering::SeqCst);
            }
        }

        let rig = Rig::new();
        rig.push("a");
        let flag = Arc::new(Flag(AtomicBool::new(false)));
        let waker = Waker::from(flag.clone());
        let mut settled = Box::pin(rig.queue.settled());
        assert!(settled
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_pending());
        assert!(!flag.0.load(Ordering::SeqCst));
        rig.run_the_drain();
        assert!(
            flag.0.load(Ordering::SeqCst),
            "the answer wakes the waiting task"
        );
        assert!(settled
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_ready());
    }

    #[test]
    fn settled_follows_an_abandoned_write_too() {
        let rig = Rig::new();
        rig.host([Host::Hang]);
        rig.push("a");
        let mut settled: LocalBoxFuture<()> = Box::pin(rig.queue.settled());
        let mut tasks = rig.spawned();
        assert!(!ready(&mut tasks[0]));
        assert!(!ready(&mut settled), "the write is on its way");
        drop(tasks);
        assert!(
            ready(&mut settled),
            "a write that was abandoned is settled as failed"
        );
    }
}
