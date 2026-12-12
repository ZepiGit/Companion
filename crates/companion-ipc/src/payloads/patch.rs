//! Payloads of the patch-notes commands (feature 06): `get_patch_notes`
//! and `open_patch_notes`. The article itself is the typed core model
//! (`companion_core::patch::PatchRelease` — text blocks only, no remote
//! URLs); this module only adds the answer envelope around it and the
//! two argument objects. No URL ever travels in the arguments: the
//! backend rebuilds the official index/article path from the validated
//! family and locale.

use companion_core::patch::{CacheStatus, PatchRelease};
use serde::{Deserialize, Serialize};

/// Arguments of `get_patch_notes`: the Data Dragon family (`"16.24"`)
/// and the UI language code (`"de"`, `"en"`, …). Both required.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GetPatchNotesArgs {
    pub family: String,
    pub lang: String,
}

/// Arguments of `open_patch_notes`: family and language like
/// [`GetPatchNotesArgs`], plus what to open — `"article"` (only when a
/// validated article for this family/locale is cached) or `"index"`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenPatchNotesArgs {
    pub family: String,
    pub lang: String,
    pub target: String,
}

/// Why no article is available, on the wire. Mirrors the backend's
/// `PatchUnavailable`; the UI shows the official index for every reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PatchNotesUnavailable {
    UnsupportedSeason,
    ArticleNotFound,
    FetchFailed,
    InvalidResponse,
}

/// The answer of `get_patch_notes`. `release` is `None` exactly when
/// `unavailable` is set; `status` says how fresh `release` is (`stale`
/// must never be presented as the current patch). `language_fallback`
/// marks the English article served for a missing translation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchNotesPayload {
    /// The requested Data Dragon family, e.g. `"16.24"`.
    pub family: String,
    /// The official display number (`"26.24"`), from the release when
    /// there is one, else the candidate the lookup tried.
    pub display: Option<String>,
    pub status: CacheStatus,
    /// The locale segment the caller asked for, e.g. `"de-de"`.
    pub requested_locale: String,
    #[serde(default)]
    pub language_fallback: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<PatchNotesUnavailable>,
    /// The official index path for the requested locale — reachable
    /// even when no article matched.
    pub index_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<PatchRelease>,
}
