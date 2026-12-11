//! The test doubles the load-chain tests of the champs tab share: a backend
//! that answers from a function and can park its first call, and the poll
//! that drives a future to completion without a runtime.

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::task::{Context, Poll, Waker};

use companion_ipc::backend::Backend;
use companion_ipc::{AppEvent, CommandName};
use futures_util::stream::Stream;
use serde_json::Value;

type Answer = Box<dyn Fn(CommandName, &Value) -> Result<Value, String>>;

/// Answers from a function of the command and its arguments, records the
/// calls and parks the first call once, so a newer call can overtake it.
pub(crate) struct Scripted {
    pub(crate) park_first: Cell<bool>,
    pub(crate) calls: RefCell<Vec<(String, Value)>>,
    answer: Answer,
}

impl Scripted {
    pub(crate) fn new(
        park_first: bool,
        answer: impl Fn(CommandName, &Value) -> Result<Value, String> + 'static,
    ) -> Self {
        Self {
            park_first: Cell::new(park_first),
            calls: RefCell::new(Vec::new()),
            answer: Box::new(answer),
        }
    }
}

impl Backend for Scripted {
    async fn invoke(&self, cmd: CommandName, args: Value) -> Result<Value, String> {
        self.calls
            .borrow_mut()
            .push((cmd.as_str().to_owned(), args.clone()));
        let answer = (self.answer)(cmd, &args);
        if self.park_first.get() {
            self.park_first.set(false);
            let mut first = true;
            std::future::poll_fn::<(), _>(move |_| {
                if first {
                    first = false;
                    Poll::Pending
                } else {
                    Poll::Ready(())
                }
            })
            .await;
        }
        answer
    }

    fn subscribe(&self) -> impl Stream<Item = AppEvent> {
        futures_util::stream::empty()
    }
}

/// Polls `future` with a noop waker until it completes.
pub(crate) fn wait_immediate<F: Future>(future: F) -> F::Output {
    let mut cx = Context::from_waker(Waker::noop());
    let mut future = std::pin::pin!(future);
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
            return output;
        }
    }
}
