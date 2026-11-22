//! The window's backend: the in-process backend `boot` installed.
//!
//! The web build keeps `WebMockBackend`. This wrapper exists so the desktop
//! window calls the same commands and reads the same event stream without a
//! second trait.

use super::host::installed;
use companion_ipc::backend::Backend;
use companion_ipc::{AppEvent, CommandName};
use serde_json::Value;
use std::sync::Arc;

pub struct DesktopBackend {
    inner: Arc<companion_backend::inproc::InProcBackend>,
}

impl DesktopBackend {
    pub fn new() -> Self {
        Self { inner: installed() }
    }

    pub async fn replay_after_loading_listener(&self) {
        let _ = self
            .invoke(CommandName::ReplayRuntimeSnapshot, serde_json::json!({}))
            .await;
    }
}

impl Default for DesktopBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl Backend for DesktopBackend {
    async fn invoke(&self, cmd: CommandName, args: Value) -> Result<Value, String> {
        self.inner.invoke(cmd, args).await
    }

    fn subscribe(&self) -> impl futures_util::Stream<Item = AppEvent> {
        self.inner.subscribe()
    }
}
