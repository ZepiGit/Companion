//! The backend seam: how UI code reaches commands and events.
//!
//! The trait stays free of Tauri, window and I/O types so it compiles
//! unchanged for native (Tauri invoke/emit, ticket 23) and for
//! `wasm32-unknown-unknown` (the pipe backend of ticket 23). Implementors
//! pick their own future and stream types via return-position `impl Trait`.

use crate::commands::CommandName;
use crate::events::AppEvent;
use futures_core::Stream;
use serde_json::Value;
use std::future::Future;

/// The seam between the backend process and the UI windows.
pub trait Backend {
    /// Runs one command with its JSON arguments and resolves to the JSON
    /// response, or to an error string the UI can show.
    fn invoke(&self, cmd: CommandName, args: Value) -> impl Future<Output = Result<Value, String>>;

    /// Every event the backend emits, in order, payload untouched.
    fn subscribe(&self) -> impl Stream<Item = AppEvent>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::CommandName;
    use crate::events::EventName;
    use serde_json::{json, value::RawValue, Value};
    use std::pin::Pin;
    use std::task::{Context, Poll, Waker};

    /// A minimal implementor proves the trait stays implementable without a
    /// runtime — the wasm pipe backend has exactly this shape.
    struct NoopBackend;

    impl Backend for NoopBackend {
        async fn invoke(&self, cmd: CommandName, _args: Value) -> Result<Value, String> {
            Ok(json!({ "command": cmd.as_str() }))
        }

        fn subscribe(&self) -> impl Stream<Item = AppEvent> {
            OneEvent { fired: false }
        }
    }

    /// Streams exactly one event; futures-core ships the trait only, so a
    /// two-line stream stands in for a real one.
    struct OneEvent {
        fired: bool,
    }

    impl Stream for OneEvent {
        type Item = AppEvent;

        fn poll_next(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Option<AppEvent>> {
            let this = self.get_mut();
            if this.fired {
                return Poll::Ready(None);
            }
            this.fired = true;
            Poll::Ready(Some(AppEvent {
                name: EventName::Status,
                payload: RawValue::from_string(
                    r#"{"source":"lcu","state":"connected"}"#.to_owned(),
                )
                .expect("raw payload is valid JSON"),
            }))
        }
    }

    /// The trait works without any async runtime: poll the future and the
    /// stream with std primitives only.
    #[test]
    fn backend_is_implementable_and_drivable_without_a_runtime() {
        let backend = NoopBackend;
        let mut cx = Context::from_waker(Waker::noop());

        let future = std::pin::pin!(backend.invoke(CommandName::GetOverlayControl, json!({})));
        let value = match future.poll(&mut cx) {
            Poll::Ready(result) => result.expect("the command succeeds"),
            Poll::Pending => panic!("the noop future resolves immediately"),
        };
        assert_eq!(value, json!({ "command": "get_overlay_control" }));

        let mut stream = std::pin::pin!(backend.subscribe());
        let event = match stream.as_mut().poll_next(&mut cx) {
            Poll::Ready(Some(event)) => event,
            other => panic!("expected one event, got {other:?}"),
        };
        assert_eq!(event.name, EventName::Status);
        assert_eq!(
            event.payload.get(),
            r#"{"source":"lcu","state":"connected"}"#
        );
        assert!(
            matches!(stream.as_mut().poll_next(&mut cx), Poll::Ready(None)),
            "the stream ends after its single item"
        );
    }
}
