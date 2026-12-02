//! The window's backend: the in-process backend `boot` installed.
//!
//! The web build keeps `WebMockBackend`. This wrapper exists so the desktop
//! window calls the same commands and reads the same event stream without a
//! second trait. A headless test builds `AppState` without `boot`; that path
//! keeps the stub, so the test does not panic on the process-global.

use companion_ipc::backend::Backend;
use companion_ipc::{AppEvent, CommandName};
use futures_util::StreamExt;
use serde_json::Value;
use std::sync::Arc;

enum DesktopInner {
    Process(Arc<companion_backend::inproc::InProcBackend>),
    /// No `boot` in this process. The commands fail the way the Linux stub
    /// fails, which is what the headless tests already assert.
    Headless(crate::backend_web::StubBackend),
}

pub struct DesktopBackend {
    inner: DesktopInner,
}

impl DesktopBackend {
    pub fn new() -> Self {
        Self {
            inner: match super::host::booted() {
                Some(inner) => DesktopInner::Process(inner),
                None => DesktopInner::Headless(crate::backend_web::StubBackend::new()),
            },
        }
    }

    pub async fn replay_after_loading_listener(&self) {
        if let Err(error) = self
            .invoke(CommandName::ReplayRuntimeSnapshot, serde_json::json!({}))
            .await
        {
            // The loading list has no other source; a silent failure read as
            // "no game".
            crate::state::log_info(&format!("replay_runtime_snapshot: {error}"));
        }
    }
}

impl Default for DesktopBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl Backend for DesktopBackend {
    async fn invoke(&self, cmd: CommandName, args: Value) -> Result<Value, String> {
        match &self.inner {
            DesktopInner::Process(inner) => inner.invoke(cmd, args).await,
            DesktopInner::Headless(stub) => stub.invoke(cmd, args).await,
        }
    }

    fn subscribe(&self) -> impl futures_util::Stream<Item = AppEvent> {
        // Take the receiver before the first await. `InProcBackend::subscribe`
        // owns that receiver, so the stream does not borrow `self`.
        let source = match &self.inner {
            DesktopInner::Process(inner) => {
                let queue = inner.handle().backend().events.subscribe_lossless();
                DesktopSource::Process(Box::pin(futures_util::stream::unfold(
                    queue,
                    |mut queue| async move {
                        let event = queue.recv().await?;
                        let event =
                            std::sync::Arc::try_unwrap(event).unwrap_or_else(|shared| AppEvent {
                                name: shared.name,
                                payload: shared.payload.clone(),
                            });
                        Some((event, queue))
                    },
                )))
            }
            DesktopInner::Headless(_) => {
                DesktopSource::Headless(Box::pin(futures_util::stream::empty()))
            }
        };
        futures_util::stream::unfold(source, |mut source| async move {
            let next = match &mut source {
                DesktopSource::Process(stream) => std::pin::Pin::new(stream).next().await,
                DesktopSource::Headless(stream) => std::pin::Pin::new(stream).next().await,
            };
            next.map(|event| (event, source))
        })
    }
}

enum DesktopSource {
    Process(std::pin::Pin<Box<dyn futures_util::Stream<Item = AppEvent> + Send>>),
    Headless(std::pin::Pin<Box<dyn futures_util::Stream<Item = AppEvent> + Send>>),
}
