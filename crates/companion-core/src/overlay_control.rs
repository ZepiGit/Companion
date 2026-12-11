//! The revision-guarded master overlay switch of `ui/overlay-control.js`.
//!
//! Every window shares one native enable state. It stays unknown until the
//! first snapshot arrives, and older IPC replies must never override newer
//! events. The pure state machine below keeps exactly the JS contract of
//! `accept`, `connect`'s hydration and `setEnabled`'s completion; the async
//! orchestration (listeners, promises) stays with the window shells, so the
//! port takes the settle results as plain values. `emissions()` counts the
//! state notifications a consumer would observe (the golden cases pin them).

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `{ enabled, revision }` — the snapshot shape of the overlay-control IPC.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OverlaySnapshot {
    pub enabled: bool,
    pub revision: i64,
}

/// The handle `setEnabled` hands out: which save this is, and which revision
/// the state had when it started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaveTicket {
    sequence: u64,
    started_revision: Option<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct OverlayControl {
    current: Option<OverlaySnapshot>,
    error: Option<String>,
    disposed: bool,
    save_sequence: u64,
    emissions: u64,
}

/// Number.isSafeInteger: |v| <= 2^53 - 1.
fn is_safe_integer(value: i64) -> bool {
    crate::overlay::js_safe_integer(&Value::Number(value.into())).is_some()
}

impl OverlayControl {
    pub fn new() -> Self {
        Self::default()
    }

    /// ui/overlay-control.js `accept`: validate the shape, drop revisions that
    /// are not newer than the current one. On success the error clears and the
    /// consumers are notified. Disposed controls accept nothing.
    pub fn accept(&mut self, value: &Value) -> bool {
        let Some(snapshot) = self.validate(value) else {
            return false;
        };
        if let Some(current) = self.current {
            if snapshot.revision <= current.revision {
                return false;
            }
        }
        self.current = Some(snapshot);
        self.error = None;
        self.emit();
        true
    }

    /// The shape guard of `accept`/`setEnabled`: an object with a boolean
    /// `enabled` and a safe non-negative integer `revision`.
    fn validate(&self, value: &Value) -> Option<OverlaySnapshot> {
        if self.disposed || !value.is_object() {
            return None;
        }
        let enabled = value.get("enabled")?.as_bool()?;
        let revision = value.get("revision")?.as_i64()?;
        if !is_safe_integer(revision) || revision < 0 {
            return None;
        }
        Some(OverlaySnapshot { enabled, revision })
    }

    /// ui/overlay-control.js `connect`, hydration half: the events already
    /// applied through `accept`, then the snapshot settles. A failed
    /// hydration cannot discredit a newer authoritative event; an invalid one
    /// fails closed with its error when nothing is known yet.
    pub fn hydrate(&mut self, result: Result<&Value, &str>) {
        match result {
            Ok(value) => {
                if !self.accept(value) && self.current.is_none() {
                    self.error = Some("Invalid overlay control snapshot".to_string());
                    self.emit();
                }
            }
            Err(cause) => {
                if !self.disposed && self.current.is_none() {
                    self.error = Some(cause.to_string());
                    self.emit();
                }
            }
        }
    }

    /// ui/overlay-control.js `setEnabled` start: sequence and starting
    /// revision for the completion guard.
    pub fn begin_save(&mut self) -> SaveTicket {
        self.save_sequence += 1;
        SaveTicket {
            sequence: self.save_sequence,
            started_revision: self.current.map(|s| s.revision),
        }
    }

    /// ui/overlay-control.js `setEnabled` completion: the save settled. A
    /// failure leaves the latest authoritative state and reports the error
    /// unless a newer event or save superseded it; a success applies like any
    /// event and clears a stale error when nothing newer happened.
    pub fn finish_save(
        &mut self,
        ticket: SaveTicket,
        result: Result<Value, String>,
    ) -> Result<(), String> {
        match result {
            Ok(value) => {
                if self.disposed {
                    return Ok(());
                }
                match self.validate(&value) {
                    None => {
                        const MESSAGE: &str = "Invalid overlay control snapshot";
                        self.fail_save(ticket, MESSAGE);
                        Err(MESSAGE.to_string())
                    }
                    Some(_) => {
                        if !self.accept(&value)
                            && ticket.sequence == self.save_sequence
                            && self.current.map(|s| s.revision) == ticket.started_revision
                        {
                            self.error = None;
                            self.emit();
                        }
                        Ok(())
                    }
                }
            }
            Err(cause) => {
                self.fail_save(ticket, &cause);
                Err(cause)
            }
        }
    }

    /// The catch path of setEnabled: the error sticks only while this save is
    /// still the latest one and the state has not moved.
    fn fail_save(&mut self, ticket: SaveTicket, cause: &str) {
        if !self.disposed
            && ticket.sequence == self.save_sequence
            && self.current.map(|s| s.revision) == ticket.started_revision
        {
            self.error = Some(cause.to_string());
            self.emit();
        }
    }

    /// ui/overlay-control.js `dispose`: the state survives, later updates are
    /// ignored.
    // Replay/test support kept out of the shipped build.
    #[cfg(any(test, feature = "test-support"))]
    pub fn dispose(&mut self) {
        self.disposed = true;
    }

    fn emit(&mut self) {
        self.emissions += 1;
    }

    pub fn get(&self) -> Option<OverlaySnapshot> {
        self.current
    }

    pub fn get_error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn is_enabled(&self) -> bool {
        self.current.is_some_and(|s| s.enabled)
    }

    /// How many state notifications a registered listener would have observed.
    pub fn emissions(&self) -> u64 {
        self.emissions
    }
}
