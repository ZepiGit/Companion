//! Re-export of the per-champion augment tiers, moved to `companion-backend`.
//! The overlay observer calls the two tier functions with an `AppHandle`, so
//! they keep that signature here; the logic takes the backend handle.
pub use companion_backend::augment_provider::*;

use serde_json::Value;
use tauri::AppHandle;

pub(crate) async fn general_tiers(app: &AppHandle, mode: &str) -> Result<Value, String> {
    companion_backend::augment_provider::general_tiers(&crate::commands::backend(app), mode).await
}

/// Champion model for one mode, served from the same bounded cache as the
/// command. The card overlay also uses it.
pub(crate) async fn champion_tiers(
    app: &AppHandle,
    champion_id: i64,
    mode: &str,
    mode_variant: Option<&str>,
) -> Result<Value, String> {
    companion_backend::augment_provider::champion_tiers(
        &crate::commands::backend(app),
        champion_id,
        mode,
        mode_variant,
    )
    .await
}
