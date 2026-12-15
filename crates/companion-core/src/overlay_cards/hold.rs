//! The hold rows, the build hotkeys and the key list the backend polls
//! (`readHold`, the hold and hotkey handlers of `bindDetails`,
//! `pushMonitoredKeys` and `hydrateDetails` of ui/overlay-cards.js).
//!
//! `overlayHold_v1` is a JSON object of panel id to `{ mode, key }`;
//! `buildHotkeys_v1` is `{ previous, next }`. A missing or broken entry falls
//! back to hold-on-Tab, the default the user asked for.

use std::collections::BTreeSet;

use serde_json::{json, Value};

use crate::builds_model::js_ordered;
use crate::overlay::panels::{distinct_hold_keys, hold_config_for, HoldConfig};
use crate::prefs::BuildHotkeys;

#[cfg(any(test, feature = "test-support"))]
use super::registry::HOLD_ROWS;
use super::registry::{build_keys, OVERLAY_PANELS};

/// A stored hold document as the page reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct HoldDoc {
    /// The stored text as parsed: object lookups read it directly (anything
    /// that is not an object reads as "no entries"), writes serialize it back.
    parsed: Value,
}

impl HoldDoc {
    /// `LolData.readJSON("overlayHold_v1", {})`: a missing value or `null`
    /// is an empty document. Returns whether the stored text was corrupt;
    /// the page removes a corrupt value on this first read.
    pub fn read(stored: Option<&str>) -> (Self, bool) {
        let (parsed, corrupt) = match stored {
            None => (json!({}), false),
            Some(text) => match serde_json::from_str::<Value>(text) {
                Ok(Value::Null) => (json!({}), false),
                Ok(value) => (value, false),
                Err(_) => (json!({}), true),
            },
        };
        (Self { parsed }, corrupt)
    }

    /// `holdConfigFor`.
    pub fn config(&self, panel: &str) -> HoldConfig {
        hold_config_for(self.parsed.as_object(), panel)
    }

    /// The text the page writes after a row changed: the document with the
    /// row replaced, serialized like `JSON.stringify`. An array keeps its
    /// elements and ignores the property; a primitive cannot take a property,
    /// so the write throws and nothing is written (`None`).
    pub fn with_row(&self, panel: &str, mode: &str, key: &str) -> Option<String> {
        match &self.parsed {
            Value::Object(map) => {
                let mut map = map.clone();
                map.insert(panel.to_owned(), json!({ "mode": mode, "key": key }));
                Some(Value::Object(js_ordered(map)).to_string())
            }
            Value::Array(_) => Some(self.parsed.to_string()),
            _ => None,
        }
    }
}

/// One hold row's controls.
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HoldRowState {
    pub panel: &'static str,
    pub mode: String,
    pub key: String,
    /// The key select is off while the mode is not "hold".
    pub key_disabled: bool,
}

/// The eight rows in card order with what the document says.
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
pub fn hold_rows(doc: &HoldDoc) -> Vec<HoldRowState> {
    HOLD_ROWS
        .iter()
        .map(|row| {
            let config = doc.config(row.panel);
            HoldRowState {
                panel: row.panel,
                key_disabled: config.mode != "hold",
                mode: config.mode,
                key: config.key,
            }
        })
        .collect()
}

/// How many panels show only while their key is held.
pub fn hold_count(doc: &HoldDoc) -> usize {
    OVERLAY_PANELS
        .iter()
        .filter(|panel| doc.config(panel.id).mode == "hold")
        .count()
}

/// `LolData.getBuildHotkeys`: the two keys as strings; a next key equal to
/// the previous one is unbound.
pub fn build_hotkeys(stored: Option<&str>) -> (String, String) {
    let value = match stored.map(serde_json::from_str::<Value>) {
        Some(Ok(value)) => value,
        _ => Value::Null,
    };
    let hotkeys = BuildHotkeys {
        previous: value
            .get("previous")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        next: value
            .get("next")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
    }
    .normalized();
    (hotkeys.previous, hotkeys.next)
}

/// The value a hotkey select shows for a stored key: the key when it is one
/// of the options, "unassigned" otherwise.
pub fn select_value(key: &str) -> String {
    if build_keys().iter().any(|option| option == key) {
        key.to_owned()
    } else {
        String::new()
    }
}

/// Which select the user changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Previous,
    Next,
}

/// The result of a hotkey change: what to write and what to say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HotkeyChange {
    /// The text for `buildHotkeys_v1`.
    pub text: String,
    /// The same key was chosen twice: the other direction was cleared.
    pub conflict: bool,
}

impl HotkeyChange {
    /// The dictionary key of the status line.
    pub fn status_key(&self) -> &'static str {
        if self.conflict {
            "settings.hotkeys.conflict"
        } else {
            "settings.hotkeys.saved"
        }
    }
}

/// The handler of a hotkey select. `previous` and `next` are the select
/// values with the user's change already in; choosing the same key for both
/// clears the other direction. The stored `next` is unbound when it equals
/// `previous`.
pub fn hotkey_change(previous: &str, next: &str, changed: Direction) -> HotkeyChange {
    let conflict = !previous.is_empty() && previous == next;
    let (previous, next) = if conflict {
        match changed {
            Direction::Previous => (previous, ""),
            Direction::Next => ("", next),
        }
    } else {
        (previous, next)
    };
    let next = if next != previous { next } else { "" };
    HotkeyChange {
        text: json!({ "previous": previous, "next": next }).to_string(),
        conflict,
    }
}

/// `LolData.distinctMonitoredKeys`: the distinct hold keys of the panels in
/// hold mode, then the two hotkeys. The backend polls exactly these.
pub fn monitored_keys(doc: &HoldDoc, hotkeys: &(String, String)) -> Vec<String> {
    monitored_keys_for(doc, hotkeys, |_| true, true)
}

/// The keys needed by the currently usable overlay modules. A disabled master
/// has no consumer at all; disabled/profile-hidden panels do not keep their
/// private hold key alive, while build hotkeys remain available for the
/// enabled overlay. The callback keeps profile resolution at the app boundary.
pub fn monitored_keys_for(
    doc: &HoldDoc,
    hotkeys: &(String, String),
    panel_enabled: impl Fn(&str) -> bool,
    master_enabled: bool,
) -> Vec<String> {
    if !master_enabled {
        return Vec::new();
    }
    let panel_ids: Vec<String> = OVERLAY_PANELS
        .iter()
        .filter(|panel| panel_enabled(panel.id))
        .map(|panel| panel.id.to_owned())
        .collect();
    let mut keys = distinct_hold_keys(doc.parsed.as_object(), &panel_ids);
    let mut seen: BTreeSet<String> = keys.iter().cloned().collect();
    for key in [&hotkeys.0, &hotkeys.1] {
        if !key.is_empty() && seen.insert(key.clone()) {
            keys.push(key.clone());
        }
    }
    keys
}

/// Hands the backend a key list only when it changed. A failed push forgets
/// the list again, so the same keys go out once more on the next change.
#[derive(Clone, Debug, Default)]
pub struct MonitorSync {
    signature: Option<String>,
}

fn signature(keys: &[String]) -> String {
    serde_json::to_string(keys).expect("strings serialize")
}

impl MonitorSync {
    /// `Some(keys)` when the list differs from the last one handed out.
    pub fn update(&mut self, keys: &[String]) -> Option<Vec<String>> {
        let next = signature(keys);
        if self.signature.as_deref() == Some(next.as_str()) {
            return None;
        }
        self.signature = Some(next);
        Some(keys.to_vec())
    }

    /// The push of `keys` failed: forget it unless a newer list replaced it.
    pub fn failed(&mut self, keys: &[String]) {
        if self.signature.as_deref() == Some(signature(keys).as_str()) {
            self.signature = None;
        }
    }
}

#[cfg(test)]
mod monitored_key_tests {
    use super::*;

    #[test]
    fn disabled_master_has_no_key_consumer() {
        let (doc, _) = HoldDoc::read(Some(r#"{"panel":{"mode":"hold","key":"C"}}"#));
        assert!(
            monitored_keys_for(&doc, &("F5".to_owned(), "F6".to_owned()), |_| true, false,)
                .is_empty()
        );
    }

    #[test]
    fn enabled_modules_keep_only_their_hold_keys_and_hotkeys() {
        let (doc, _) = HoldDoc::read(Some(
            r#"{"panel":{"mode":"hold","key":"C"},"skills":{"mode":"hold","key":"V"}}"#,
        ));
        assert_eq!(
            monitored_keys_for(
                &doc,
                &("F5".to_owned(), "".to_owned()),
                |panel| panel == "panel",
                true,
            ),
            ["C", "F5"]
        );
    }
}
