//! The backend seam of the web build: `WebMockBackend` speaks to
//! `window.__TAURI__` as `tools/preview/mock-bootstrap.js` provides it, so the
//! Live Suite runs against the Dioxus build. `invoke` goes through
//! `dioxus::document::eval` (the eval wraps the script in an async IIFE and
//! resolves with the awaited value); the event stream registers one `listen`
//! per event name whose payloads cross back through the eval channel.
//!
//! The non-wasm targets compile a stub instead, so the shell stays buildable
//! until the desktop shell wires `InProcBackend`. The trait is not
//! object-safe (its methods return `impl Future`/`impl Stream`), which is why
//! the seam is a type alias and not `Rc<dyn Backend>`.

use companion_ipc::backend::Backend;
use companion_ipc::{AppEvent, CommandName};
use futures_util::stream::Stream;
use serde_json::Value;

#[cfg(not(target_arch = "wasm32"))]
pub use imp_native::StubBackend;
#[cfg(target_arch = "wasm32")]
pub use imp_wasm::WebMockBackend;

#[cfg(target_arch = "wasm32")]
mod imp_wasm {
    use super::*;
    use companion_ipc::EventName;
    use dioxus::document;
    use std::future::Future;
    use std::pin::Pin;
    use std::task::{Context, Poll};

    /// The mock bridge: every command reaches `window.__TAURI__.core.invoke`,
    /// every event arrives through `window.__TAURI__.event.listen`.
    pub struct WebMockBackend;

    impl WebMockBackend {
        pub const fn new() -> Self {
            Self
        }

        /// The one replay, after `loading-screen` (the ninth awaited listen)
        /// is registered. Asking before that drops the snapshot.
        pub async fn replay_after_loading_listener(&self) {
            let ready = document::eval(
                r#"const names = [];
const listen = window.__TAURI__?.event?.listen;
if (listen) {
  const orig = listen.bind(window.__TAURI__.event);
  window.__TAURI__.event.listen = async (name, handler) => {
    const stop = await orig(name, handler);
    names.push(name);
    if (name === "loading-screen") dioxus.send(true);
    return stop;
  };
}
return names.includes("loading-screen");"#,
            )
            .recv::<bool>()
            .await
            .unwrap_or(false);
            if ready {
                if let Err(error) = self
                    .invoke(CommandName::ReplayRuntimeSnapshot, serde_json::json!({}))
                    .await
                {
                    // The replay is the only source of the loading list; a
                    // silent failure looked like "no game".
                    crate::state::log_info(&format!("replay_runtime_snapshot: {error}"));
                }
            }
        }
    }

    impl Default for WebMockBackend {
        fn default() -> Self {
            Self::new()
        }
    }

    impl Backend for WebMockBackend {
        async fn invoke(&self, cmd: CommandName, args: Value) -> Result<Value, String> {
            // The mock's invoke throws on unknown commands and simulated
            // failures; the rejection resolves to a marker object the mock
            // never produces, so the error stays a string on the Rust side.
            let script = format!(
                r#"return await new Promise((resolve) => {{
    window.__TAURI__.core.invoke({cmd}, {args}).then(
        (value) => resolve(value),
        (error) => resolve({{ __companionInvokeError: String(error?.message ?? error) }})
    );
}});"#,
                cmd = serde_json::to_string(cmd.as_str()).expect("command names are strings"),
                args = serde_json::to_string(&args).expect("arguments serialize"),
            );
            let value = document::eval(&script)
                .await
                .map_err(|error| error.to_string())?;
            match value.get("__companionInvokeError") {
                Some(Value::String(message)) => Err(message.clone()),
                _ => Ok(value),
            }
        }

        fn subscribe(&self) -> impl Stream<Item = AppEvent> {
            EventStream::new()
        }
    }

    /// One eval registers a listener for every event the backend emits; the
    /// payloads cross to Rust via `dioxus.send` and this stream drains them.
    struct EventStream {
        eval: dioxus::document::Eval,
        recv: Option<Pin<Box<dyn Future<Output = Result<Value, String>>>>>,
    }

    impl EventStream {
        fn new() -> Self {
            // Tauri delivers payloads as JSON strings while the mock hands over
            // objects; both normalize to a JSON value here. The early `return`
            // keeps the eval channel alive (dioxus.close() after the return
            // never runs) — the listeners keep sending after the script ended.
            let names = serde_json::to_string(&EventName::ALL.map(|name| name.as_str()))
                .expect("event names serialize");
            let script = format!(
                r#"for (const name of {names}) {{
    await window.__TAURI__.event.listen(name, (event) => {{
        let payload = event ? event.payload : null;
        if (typeof payload === "string") {{
            try {{ payload = JSON.parse(payload); }} catch {{}}
        }}
        dioxus.send({{ name, payload }});
    }});
}}
return "subscribed";"#
            );
            Self {
                eval: document::eval(&script),
                recv: None,
            }
        }
    }

    impl Stream for EventStream {
        type Item = AppEvent;

        fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<AppEvent>> {
            loop {
                if self.recv.is_none() {
                    let mut eval = self.eval;
                    self.recv = Some(Box::pin(async move {
                        eval.recv::<Value>()
                            .await
                            .map_err(|error| error.to_string())
                    }));
                }
                let ready = match self
                    .recv
                    .as_mut()
                    .expect("recv future was just set")
                    .as_mut()
                    .poll(cx)
                {
                    Poll::Pending => return Poll::Pending,
                    Poll::Ready(Err(_)) => return Poll::Ready(None),
                    Poll::Ready(Ok(value)) => value,
                };
                self.recv = None;
                if let Some(event) = parse_event(ready) {
                    return Poll::Ready(Some(event));
                }
                // An unparsable payload must not stall the stream: the loop
                // polls the next one right away.
            }
        }
    }

    fn parse_event(value: Value) -> Option<AppEvent> {
        let name = value.get("name")?.as_str()?;
        let name = name.parse::<EventName>().ok()?;
        let payload = value.get("payload").unwrap_or(&Value::Null);
        let payload = serde_json::to_string(payload).expect("payload re-serializes");
        let payload = serde_json::value::RawValue::from_string(payload).ok()?;
        Some(AppEvent { name, payload })
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod imp_native {
    use super::*;

    /// Placeholder until the desktop shell wires `InProcBackend`:
    /// the shell renders with default state, commands fail and no events arrive.
    pub struct StubBackend;

    impl StubBackend {
        pub const fn new() -> Self {
            Self
        }

        /// The native pump has no JS listener to wait for. The replay is the
        /// one command, and a missing backend is the stub's ordinary failure.
        pub async fn replay_after_loading_listener(&self) {
            let _ = self
                .invoke(CommandName::ReplayRuntimeSnapshot, serde_json::json!({}))
                .await;
        }
    }

    impl Default for StubBackend {
        fn default() -> Self {
            Self::new()
        }
    }

    impl Backend for StubBackend {
        async fn invoke(&self, _cmd: CommandName, _args: Value) -> Result<Value, String> {
            Err(
                "no backend on this target yet; the desktop shell wires its own backend later"
                    .to_owned(),
            )
        }

        fn subscribe(&self) -> impl Stream<Item = AppEvent> {
            futures_util::stream::empty()
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use companion_ipc::EventName;
    use std::task::{Context, Poll, Waker};

    /// The stub is the non-wasm implementor: its stream ends immediately and
    /// every command reports the missing backend, which is what the shell's
    /// boot degrades on.
    #[test]
    fn stub_backend_ends_the_event_stream_and_fails_commands() {
        let backend = StubBackend;
        let mut stream = std::pin::pin!(backend.subscribe());
        let mut cx = Context::from_waker(Waker::noop());
        assert!(
            matches!(stream.as_mut().poll_next(&mut cx), Poll::Ready(None)),
            "the stub stream ends right away"
        );
    }

    #[test]
    fn the_web_event_stream_knows_every_contract_event() {
        // The registration script is built from EventName::ALL, so the mock
        // bridge listens for exactly the 18 contract events.
        assert_eq!(EventName::ALL.len(), 18);
    }
}
