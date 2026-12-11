//! The window's backend: the in-process backend `boot` installed.
//!
//! The web build keeps `WebMockBackend`. This wrapper exists so the desktop
//! window calls the same commands and reads the same event stream without a
//! second trait. A headless test builds `AppState` without `boot`; that path
//! keeps the stub, so the test does not panic on the process-global.

use companion_ipc::backend::Backend;
use companion_ipc::{AppEvent, CommandName};
use serde_json::Value;
use std::pin::Pin;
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
        // `InProcBackend::subscribe` owns the lossless receiver and unwraps
        // the shared events the same way, so the window stream is its stream;
        // the stub's stream is empty. Boxing only unifies the two arms.
        let source: Pin<Box<dyn futures_util::Stream<Item = AppEvent> + Send>> = match &self.inner {
            DesktopInner::Process(inner) => Box::pin(inner.subscribe()),
            DesktopInner::Headless(stub) => Box::pin(stub.subscribe()),
        };
        source
    }
}
