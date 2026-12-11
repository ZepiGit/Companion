//! The heal-relic card's snapshot state (`validRelicSnapshot`, `acceptRelic`,
//! `relicEnabled` and `paintRelicStatus` of ui/overlay-cards.js).
//!
//! The opt-in belongs to the backend. Only a valid snapshot counts as
//! confirmed; until one arrives the switch stays unknown. One accept function
//! serves the event, the getter and the setter reply, and only a higher
//! revision replaces the state: an older reply rolls nothing back.

use serde_json::Value;

use crate::i18n::{t, Lang};

use super::registry::PREFIX;

const STATUSES: [&str; 5] = [
    "off",
    "waiting",
    "needs_calibration",
    "tracking",
    "unavailable",
];

/// The status line is still fresh while the observation is at most this old.
const FRESH_MS: f64 = 1200.0;

/// `Number.MAX_SAFE_INTEGER`.
const MAX_SAFE: f64 = 9_007_199_254_740_991.0;

/// The dictionary key of a reason code; a code the page does not know shows
/// the generic text and never the raw code.
fn reason_key(code: &str) -> &'static str {
    match code {
        "unsupported_context" => "relic.reason.context",
        "calibration_read_failed" => "relic.reason.calibrationRead",
        "missing_geometry" => "relic.reason.geometry",
        "not_foreground" => "relic.reason.foreground",
        "capture_error" => "relic.reason.capture",
        "stale_live" | "stale_frame" => "relic.reason.stale",
        "clock_stalled" | "invalid_live_clock" => "relic.reason.clock",
        "unsupported_platform" => "relic.reason.platform",
        "master_disabled" => "relic.reason.master",
        "live_unavailable" => "relic.reason.live",
        _ => "relic.reason.unknown",
    }
}

/// `nullableNumber`: `null` or a finite number; a missing field is neither.
fn nullable_number(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Null) => true,
        Some(Value::Number(number)) => number.as_f64().is_some_and(f64::is_finite),
        _ => false,
    }
}

fn nullable_string(value: Option<&Value>) -> bool {
    matches!(value, Some(Value::Null | Value::String(_)))
}

fn safe_revision(value: Option<&Value>) -> Option<i64> {
    let number = value?.as_f64()?;
    (number.fract() == 0.0 && (0.0..=MAX_SAFE).contains(&number)).then_some(number as i64)
}

/// `validRelicSnapshot`: schema 1, a safe revision, a known status, string or
/// `null` session and reason, and exactly four relic rows `heal:1` to
/// `heal:4`.
fn valid_snapshot(snapshot: &Value) -> bool {
    let Some(object) = snapshot.as_object() else {
        return false;
    };
    if object.get("schemaVersion").and_then(Value::as_f64) != Some(1.0)
        || safe_revision(object.get("revision")).is_none()
        || !object
            .get("status")
            .and_then(Value::as_str)
            .is_some_and(|status| STATUSES.contains(&status))
        || !nullable_string(object.get("sessionKey"))
        || !nullable_string(object.get("reason"))
        || !nullable_number(object.get("observedAtUnixMs"))
    {
        return false;
    }
    let Some(rows) = object.get("relics").and_then(Value::as_array) else {
        return false;
    };
    rows.len() == 4
        && rows.iter().enumerate().all(|(index, row)| {
            let Some(row) = row.as_object() else {
                return false;
            };
            row.get("id").and_then(Value::as_str) == Some(&format!("heal:{}", index + 1))
                && row
                    .get("state")
                    .and_then(Value::as_str)
                    .is_some_and(|state| ["present", "absent", "unknown"].contains(&state))
                && nullable_number(row.get("pickupGameTime"))
                && nullable_number(row.get("nextSpawnGameTime"))
                && (matches!(row.get("assumption"), Some(Value::Null))
                    || row.get("assumption").and_then(Value::as_str) == Some("wiki-beam-2.5s"))
        })
}

/// The parts of the accepted snapshot the card shows.
#[derive(Clone, Debug, PartialEq)]
struct Shown {
    status: String,
    reason: Option<String>,
    observed_at: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct RelicState {
    shown: Option<Shown>,
    highwater: i64,
}

impl Default for RelicState {
    fn default() -> Self {
        Self {
            shown: None,
            highwater: -1,
        }
    }
}

impl RelicState {
    /// `acceptRelic`: a valid snapshot with a revision above everything seen
    /// replaces the state.
    pub fn accept(&mut self, snapshot: &Value) -> bool {
        if !valid_snapshot(snapshot) {
            return false;
        }
        let revision =
            safe_revision(snapshot.get("revision")).expect("a valid snapshot has a revision");
        if revision <= self.highwater {
            return false;
        }
        self.highwater = revision;
        self.shown = Some(Shown {
            status: snapshot["status"]
                .as_str()
                .expect("a valid status")
                .to_owned(),
            reason: snapshot["reason"].as_str().map(str::to_owned),
            observed_at: snapshot["observedAtUnixMs"].as_f64(),
        });
        true
    }

    /// What the card paints besides the clock: the switch state, the status
    /// and the reason. Equal before and after an event means nothing visible
    /// changed.
    pub fn signature(&self) -> Option<(String, Option<String>)> {
        self.shown
            .as_ref()
            .map(|shown| (shown.status.clone(), shown.reason.clone()))
    }

    /// The highest revision taken so far; `-1` before the first snapshot.
    // Replay/test support kept out of the shipped build.
    #[cfg(any(test, feature = "test-support"))]
    pub fn highwater(&self) -> i64 {
        self.highwater
    }

    /// `relicEnabled`: the opt-in is on in every status but `off`; unknown
    /// until a valid snapshot arrived.
    pub fn enabled(&self) -> Option<bool> {
        self.shown.as_ref().map(|shown| shown.status != "off")
    }

    /// The reply to the setter (`None` when the command failed): it must be a
    /// valid snapshot, which is offered to the accept rule like any event. The
    /// confirmed value is whatever the state says afterwards, so an older
    /// reply confirms the newer state; `None` means the write confirmed
    /// nothing.
    pub fn write_result(&mut self, reply: Option<&Value>) -> Option<bool> {
        let snapshot = reply.filter(|snapshot| valid_snapshot(snapshot))?;
        self.accept(snapshot);
        self.enabled()
    }

    /// `paintRelicStatus`: the status and its translated cause. A tracking
    /// state whose observation is older than the local TTL shows the expired
    /// text; the opt-in itself stays.
    pub fn status_text(&self, lang: Lang, now_ms: f64) -> String {
        let Some(shown) = &self.shown else {
            let key = format!("{PREFIX}unknown");
            return t(&key, lang).into_owned();
        };
        let mut reason = shown.reason.as_deref().map(reason_key);
        if shown.status == "tracking" {
            let age = shown
                .observed_at
                .map_or(f64::INFINITY, |observed| now_ms - observed);
            if !(0.0..=FRESH_MS).contains(&age) {
                reason = Some("relic.reason.stale");
            }
        }
        let status_key = format!("relic.status.{}", shown.status);
        let status = t(&status_key, lang);
        match reason {
            Some(key) => format!("{status} — {}", t(key, lang)),
            None => status.into_owned(),
        }
    }
}
