//! The overlay process side of the pipe session's start.
//!
//! The process speaks the protocol through a [`ClientSession`] over the
//! user-bound named pipe (ticket 23); the handshake is `ClientSession::new`,
//! and the named-pipe connect stays in the binary. On start it asks the host for the three things the shell
//! cannot reconstruct from the event stream alone: the storage snapshot, the
//! master-switch snapshot, and a replay of the runtime events.

use companion_ipc::commands::{
    CommandName, GetOverlayControlArgs, ReplayRuntimeSnapshotArgs, StorageInitializeArgs,
};
use companion_ipc::protocol::session::{ClientSession, SessionError};
use serde_json::Value;

use crate::store::OverlayState;
use tokio::io::{AsyncRead, AsyncWrite};

/// The two snapshots the shell cannot reconstruct from the event stream,
/// asked over a session that has completed its handshake. The replay's events
/// arrive on the event stream, not here. Generic over the transport so tests
/// can drive it on a duplex pipe; the binary passes the named-pipe client.
pub async fn startup_snapshots<S>(
    session: &ClientSession<S>,
) -> Result<StartupSnapshots, SessionError>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let storage = session
        .invoke(
            CommandName::StorageInitialize.as_str(),
            serde_json::to_value(StorageInitializeArgs::default()).expect("args serialize"),
        )
        .await?;
    let control = session
        .invoke(
            CommandName::GetOverlayControl.as_str(),
            serde_json::to_value(GetOverlayControlArgs {}).expect("args serialize"),
        )
        .await?;
    session
        .invoke(
            CommandName::ReplayRuntimeSnapshot.as_str(),
            serde_json::to_value(ReplayRuntimeSnapshotArgs {}).expect("args serialize"),
        )
        .await?;
    Ok(StartupSnapshots { storage, control })
}

/// Like [`startup_snapshots`], and writes both replies into `state`.
#[cfg(any(test, feature = "test-support"))]
pub async fn startup_into<S>(
    session: &ClientSession<S>,
    state: &mut OverlayState,
) -> Result<(), SessionError>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    startup_snapshots(session).await?.apply(state);
    Ok(())
}

/// What the host answered to the two startup commands.
pub struct StartupSnapshots {
    storage: Value,
    control: Value,
}

impl StartupSnapshots {
    /// Writes both replies into the store. The revision rule still drops a
    /// control snapshot that is older than an event already applied.
    pub fn apply(&self, state: &mut OverlayState) {
        if let Some(entries) = storage_entries(&self.storage) {
            state.apply_storage_snapshot(entries);
        }
        state.apply_control_snapshot(&self.control);
    }
}

/// The storage snapshot is a string map.
fn storage_entries(value: &Value) -> Option<Vec<(String, String)>> {
    let entries = value
        .as_object()?
        .iter()
        .filter_map(|(key, value)| value.as_str().map(|text| (key.clone(), text.to_owned())))
        .collect();
    Some(entries)
}
