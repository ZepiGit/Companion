//! Re-export of the match history, moved to `companion-backend`. The sync
//! reads the League client through the watcher until the LCU moves into the
//! backend crate; `WatcherLcu` is that bridge, and `sync` keeps the signature
//! the watcher and the LCU module call.

pub use companion_backend::match_history::*;

use crate::state::AppState;
use crate::storage::Storage;
use serde_json::Value;

/// The LCU access of the sync, backed by the watcher's credential lookup.
pub(crate) struct WatcherLcu<'a>(pub(crate) &'a AppState);

impl LcuReader for WatcherLcu<'_> {
    async fn fetch(&self, path: &str) -> Option<Value> {
        crate::game_watcher::lcu_fetch(self.0, path).await
    }

    async fn fetch_detail(&self, path: &str) -> DetailFetch {
        match crate::game_watcher::lcu_detail_fetch(self.0, path).await {
            crate::lcu_client::DetailFetch::Available(detail) => DetailFetch::Available(detail),
            crate::lcu_client::DetailFetch::Permanent => DetailFetch::Permanent,
            crate::lcu_client::DetailFetch::Transient => DetailFetch::Transient,
        }
    }
}

/// Mirrors new games from the LCU into the local DB.
pub async fn sync(state: &Storage, app_state: &AppState) -> Result<Value, String> {
    companion_backend::match_history::sync(state, &WatcherLcu(app_state)).await
}
