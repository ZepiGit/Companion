//! The shell's storage write chain, ported from `ui/storage.js:133-160`.
//!
//! Every local mutation leaves the shell as one `storage_set`/`storage_remove`
//! invoke. The JS serializes them over `writeQueue.then(...)`; this chain is
//! its Rust twin: one write out at a time, in issue order, and the next one
//! leaves only after the previous answer settled its ticket
//! (`write_succeeded`/`write_failed`). Two drags in quick succession must
//! never race their invokes, or the database keeps the older map while the
//! surface shows the newer one.
//!
//! Pure async: the host call and the ticket confirmation are injected, so the
//! FIFO order runs its oracle natively without a pipe.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use companion_core::prefs::WriteTicket;
use serde_json::Value;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

/// One write waiting in the chain: the host command, its arguments and the
/// pref-store ticket the answer settles.
pub struct QueuedWrite {
    pub command: &'static str,
    pub args: Value,
    pub ticket: WriteTicket,
}

/// The host call the chain makes per write. A trait object keeps the chain
/// free of the pipe types; the binary implements it over the live session.
pub trait WriteHost: Send + Sync + 'static {
    /// Runs the storage command and resolves to the host's answer.
    fn invoke(
        &self,
        command: &'static str,
        args: Value,
    ) -> Pin<Box<dyn Future<Output = Result<Value, String>> + Send>>;
}

/// The FIFO write chain. `push` is what `Shell::save_panel_pos` calls on the
/// UI thread; `run` drives the queue from one background task.
pub struct WriteChain {
    sender: UnboundedSender<QueuedWrite>,
}

impl WriteChain {
    /// Creates the chain; the caller drives `run` exactly once.
    pub fn new() -> (Self, UnboundedReceiver<QueuedWrite>) {
        let (sender, receiver) = unbounded_channel();
        (Self { sender }, receiver)
    }

    /// Queues one write. Issue order is chain order. A chain whose drain
    /// task has ended takes no write: the write comes back in the error so
    /// the caller can tell it was not queued. The pipe shell only logs it:
    /// its callers hold the store lock, and the chain ends only at shutdown.
    pub fn push(&self, write: QueuedWrite) -> Result<(), Box<QueuedWrite>> {
        // An unbounded queue mirrors the JS write chain, which grows freely
        // and is fed by drags at pointer rate.
        self.sender.send(write).map_err(|error| Box::new(error.0))
    }

    /// Drains the queue forever: one write out at a time, in issue order.
    /// `confirm` settles the ticket — success, or the rollback signal —
    /// before the next write leaves. Over the pipe the session waits for a
    /// storage write's answer as long as it lives, so an error here is the
    /// host's refusal or the end of the session, never a write the host
    /// commits after the caller stopped waiting.
    pub async fn run<C>(
        mut receiver: UnboundedReceiver<QueuedWrite>,
        host: Arc<dyn WriteHost>,
        confirm: C,
    ) where
        C: Fn(&WriteTicket, &Result<Value, String>),
    {
        while let Some(write) = receiver.recv().await {
            let outcome = host.invoke(write.command, write.args).await;
            confirm(&write.ticket, &outcome);
        }
    }
}
