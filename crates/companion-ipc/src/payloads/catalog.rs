//! The load status that `get_item_db` and `get_static_meta` carry when the
//! caller asks for it with `withStatus: true`: which patch loaded, which one
//! the manifest named, whether the optional item evidence was complete, and,
//! when a load fails, the manifest it asked and the server's wait.
//!
//! Without the argument both commands answer as before, byte for byte: the
//! item table keyed by id, the meta object, a plain error text. With it:
//!
//! - `get_item_db` answers an envelope `{ items, version, manifestVersion,
//!   manifestStale, manifestRecheckAfterMs, evidenceComplete,
//!   evidenceRecheckAfterMs, fallbackError?, retryAfterMs? }`; `items` is the
//!   table of before, `evidenceRecheckAfterMs` the time until the check of the
//!   table's evidence ends (shared by every language of the patch).
//! - `get_static_meta` answers the meta object of before with the manifest
//!   fields (and `fallbackError`, `retryAfterMs`) added.
//! - a failed load is an error whose text is a JSON object `{ error,
//!   manifestVersion, manifestStale, manifestRecheckAfterMs, retryAfterMs? }`;
//!   `error` is the text of before, `manifestVersion` is `null` when the
//!   manifest itself failed.
//!
//! Every reader takes both shapes: a host that ignores the argument (an older
//! one, the preview mock) answers the bare table, the meta object without the
//! fields and a plain error text, and the status reads as unknown. The fields
//! are `Field`s, so a key that is absent stays absent and a `null` stays
//! `null` when a payload is written again.

use companion_core::catalog_loads::ManifestFailure;
use companion_core::item_status::{FailureReport, ItemReport, ManifestNews};
use companion_core::meta_chain::MetaResult;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::Field;

/// The argument that asks a catalog command for its load status.
pub const WITH_STATUS: &str = "withStatus";

/// The argument that keeps a failure of the newest patch from falling back to
/// its predecessor; absent (the old behaviour) the host falls back.
pub(crate) const ALLOW_FALLBACK: &str = "allowFallback";

/// The arguments of `get_item_db` and `get_static_meta` that ask for the load
/// status, for `locale` or the host's own when `None`, on a cold start.
pub fn status_args(locale: Option<&str>) -> Value {
    match locale {
        Some(locale) => json!({ "locale": locale, WITH_STATUS: true }),
        None => json!({ WITH_STATUS: true }),
    }
}

/// The argument that names the patch to load.
pub(crate) const VERSION: &str = "version";

/// The argument that names the predecessor a cold load of `version` takes.
pub(crate) const FALLBACK_VERSION: &str = "fallbackVersion";

/// [`status_args`] of a load whose key names the patch `version` (what the
/// manifest call told) and that may take the manifest's predecessor only when
/// `cold`: only a load begun without a catalog in use may
/// (`!this.itemVersion`, `!this.metaVersion`, ui/shared.js:354-355, 500-501),
/// so a warm load asks with `allowFallback: false` and the newest patch's
/// failure is its answer at once. A cold load names the predecessor its
/// manifest call named (`fallback`), so the host tries exactly that one
/// (`candidates = previous ? [version, previous] : [version]`,
/// ui/shared.js:355-356), not the predecessor of a list it learned later.
pub fn load_args(
    locale: Option<&str>,
    version: Option<&str>,
    cold: bool,
    fallback: Option<&str>,
) -> Value {
    let mut args = status_args(locale);
    if !cold {
        args[ALLOW_FALLBACK] = Value::Bool(false);
    }
    if let Some(version) = version {
        args[VERSION] = Value::from(version);
        if let Some(fallback) = fallback.filter(|_| cold) {
            args[FALLBACK_VERSION] = Value::from(fallback);
        }
    }
    args
}

/// The answer of `get_data_dragon_version` as the manifest step reads it:
/// what the manifest said, or why it failed (a JSON error text, or any other
/// text, which says nothing about the window).
pub fn manifest_answer_of(answer: Result<Value, String>) -> Result<ManifestNews, ManifestFailure> {
    match answer {
        Ok(value) => serde_json::from_value::<ManifestStatus>(value)
            .ok()
            .and_then(|status| status.news())
            .filter(|news| news.version.is_some())
            .ok_or_else(|| ManifestFailure {
                error: "get_data_dragon_version answered no patch".to_owned(),
                retry_after_ms: None,
                recheck_after_ms: None,
            }),
        Err(text) => {
            let failure = StaticLoadFailure::from_error_text(&text);
            let report = failure.report();
            Err(ManifestFailure {
                error: failure.error,
                retry_after_ms: report.retry_after_ms,
                recheck_after_ms: report.manifest.and_then(|news| news.recheck_after_ms),
            })
        }
    }
}

/// The manifest a load asked (`LolData.version`, `versionStatus`,
/// `_versionNextCheck` of the call), shared by every status shape.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestStatus {
    /// The newest patch of the manifest; `null` when the manifest failed and
    /// no list was known.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub manifest_version: Field<String>,
    /// The manifest recheck failed and the last known list served.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub manifest_stale: Field<bool>,
    /// Milliseconds after the reply until the host checks the manifest again.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub manifest_recheck_after_ms: Field<u64>,
    /// The predecessor of the newest patch in the manifest list, which a cold
    /// load falls back to (`get_data_dragon_version` only).
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub manifest_previous: Field<String>,
}

impl ManifestStatus {
    /// The manifest as `companion_core::item_status` reads it; `None` when
    /// the host did not say (the key is absent).
    pub fn news(&self) -> Option<ManifestNews> {
        if self.manifest_version.is_absent() {
            return None;
        }
        Some(ManifestNews {
            version: self.manifest_version.value().cloned(),
            stale: self.manifest_stale.copied().unwrap_or(false),
            recheck_after_ms: self.manifest_recheck_after_ms.copied(),
            previous: self.manifest_previous.value().cloned(),
        })
    }

    /// The fields for what `news` says.
    pub fn of(news: &ManifestNews) -> Self {
        Self {
            manifest_version: news.version.clone().map_or(Field::Null, Field::Value),
            manifest_stale: Field::Value(news.stale),
            manifest_recheck_after_ms: news.recheck_after_ms.map_or(Field::Absent, Field::Value),
            manifest_previous: news.previous.clone().map_or(Field::Absent, Field::Value),
        }
    }
}

/// The answer of `get_item_db` with `withStatus`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemDbPayload {
    /// The item table keyed by id, the answer without `withStatus`.
    pub items: Value,
    /// The patch the table is of (`LolData.itemVersion`).
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub version: Field<String>,
    #[serde(flatten)]
    pub manifest: ManifestStatus,
    /// Both parts of the optional CommunityDragon evidence were usable.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub evidence_complete: Field<bool>,
    /// Milliseconds after the reply until the check of the evidence of the
    /// table's patch ends (`evidence.revalidateAt`).
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub evidence_recheck_after_ms: Field<u64>,
    /// Why the newest patch did not load, when the table is its
    /// predecessor's.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub fallback_error: Field<String>,
    /// The server's `Retry-After` for the newest patch, in ms after the reply.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub retry_after_ms: Field<u64>,
}

impl ItemDbPayload {
    /// A `get_item_db` reply in either shape: the envelope, or the bare
    /// table of a host that ignored `withStatus`, which becomes an envelope
    /// without any status.
    pub fn from_reply(reply: Value) -> Result<Self, String> {
        let is_envelope = reply.get("items").is_some_and(Value::is_object);
        if is_envelope {
            return serde_json::from_value(reply)
                .map_err(|error| format!("get_item_db envelope: {error}"));
        }
        if !reply.is_object() {
            return Err("get_item_db ohne Item-Tabelle".to_owned());
        }
        Ok(Self {
            items: reply,
            ..Self::default()
        })
    }

    /// What the reply says about the load, for `companion_core::item_status`.
    /// A reply without the evidence flag takes it from the table
    /// (`table_evidence`), the reading of an older host.
    pub fn report(&self, table_evidence: impl FnOnce() -> bool) -> ItemReport {
        ItemReport {
            version: self.version.value().cloned(),
            manifest: self.manifest.news(),
            evidence_complete: self
                .evidence_complete
                .copied()
                .unwrap_or_else(table_evidence),
            retry_after_ms: self.retry_after_ms.copied(),
            evidence_recheck_after_ms: self.evidence_recheck_after_ms.copied(),
        }
    }
}

/// The status fields of a `get_static_meta` reply: the manifest, and, when
/// the catalog is the manifest's predecessor's, why the newest patch failed
/// and the server's wait.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetaStatus {
    /// The patch the catalog is of.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub version: Field<String>,
    #[serde(flatten)]
    pub manifest: ManifestStatus,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub fallback_error: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub retry_after_ms: Field<u64>,
}

impl MetaStatus {
    /// The status of a `get_static_meta` reply; a reply without the fields
    /// (an older host) says nothing. Only the status keys are copied out: the
    /// reply also carries the champion/rune/spell catalogs (hundreds of KiB),
    /// and cloning it per meta load was the whole cost.
    pub fn of_reply(reply: &Value) -> Self {
        const STATUS_KEYS: [&str; 7] = [
            "version",
            "manifestVersion",
            "manifestStale",
            "manifestRecheckAfterMs",
            "manifestPrevious",
            "fallbackError",
            "retryAfterMs",
        ];
        let Some(object) = reply.as_object() else {
            return Self::default();
        };
        let mut status = serde_json::Map::new();
        for key in STATUS_KEYS {
            if let Some(value) = object.get(key) {
                status.insert(key.to_owned(), value.clone());
            }
        }
        serde_json::from_value(Value::Object(status)).unwrap_or_default()
    }

    /// How the load ended, for `companion_core::meta_chain`: the catalog of
    /// the patch asked for, or the predecessor's when the reply names why the
    /// newest patch failed.
    pub fn result(&self) -> MetaResult {
        match (self.fallback_error.value(), self.version.value()) {
            (Some(error), Some(version)) => MetaResult::Fallback {
                version: version.clone(),
                error: error.clone(),
                retry_after_ms: self.retry_after_ms.copied(),
            },
            _ => MetaResult::Loaded,
        }
    }
}

/// The error text of a catalog command asked `withStatus`, parsed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StaticLoadFailure {
    /// The error text of before.
    pub error: String,
    #[serde(flatten)]
    pub manifest: ManifestStatus,
    /// The server's `Retry-After`, in ms after the reply.
    #[serde(default, skip_serializing_if = "Field::is_absent")]
    pub retry_after_ms: Field<u64>,
}

impl StaticLoadFailure {
    /// The error text the command writes.
    pub fn to_error_text(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| self.error.clone())
    }

    /// An error of a catalog command: the JSON object of a host that was
    /// asked `withStatus`, or any other text (an older host, the transport, a
    /// bad argument), which is the error itself and says nothing more.
    pub fn from_error_text(text: &str) -> Self {
        serde_json::from_str::<Self>(text)
            .ok()
            .filter(|_| text.trim_start().starts_with('{'))
            .unwrap_or_else(|| Self {
                error: text.to_owned(),
                ..Self::default()
            })
    }

    /// What the failure says, for `companion_core::item_status`.
    pub fn report(&self) -> FailureReport {
        FailureReport {
            manifest: self.manifest.news(),
            retry_after_ms: self.retry_after_ms.copied(),
        }
    }
}
