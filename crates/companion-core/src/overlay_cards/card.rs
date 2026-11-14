//! The switch state of one card: `refreshRecord`, the change handler of
//! `bindCard` and `paintCard` of ui/overlay-cards.js.
//!
//! A card shows the value its owner last confirmed. A write never shows its
//! value optimistically: the switch locks while the write runs, the reply (or
//! the failure) decides, and a confirmed update from the owner that arrives
//! during the write wins over the write's own outcome. A failure stays
//! visible until a confirmed update clears it.

use crate::i18n::{t, Lang};

use super::registry::PREFIX;

/// What a card's owner says about its switch while a card is external (the
/// jungler: its tracker controller decides busy and failed).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct External {
    /// The controller has a save in flight.
    pub pending: bool,
    /// The controller reports a load or save error.
    pub failed: bool,
}

/// The record of one card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CardRecord {
    /// The last confirmed value; `None` until the owner answered.
    pub confirmed: Option<bool>,
    pub busy: bool,
    pub error: bool,
    /// The loading card's live switches failed to hydrate or save.
    pub live_error: bool,
    /// A confirmed update arrived while a write was running.
    pending_confirmation: bool,
}

/// What a card paints.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardView {
    /// `data-state`: `busy`, `enabled`, `disabled` or `unknown`.
    pub state: &'static str,
    /// `data-error`.
    pub error: bool,
    /// The switch is checked. Meaningless for an external card, whose binder
    /// owns it.
    pub checked: bool,
    /// The switch is disabled: unknown or busy.
    pub disabled: bool,
    pub busy: bool,
    /// The switch carries the failure as its title.
    pub failed_title: bool,
    /// The status line is the busy, state and failure texts.
    pub state_key: &'static str,
    pub failed: bool,
    pub external: bool,
}

impl CardRecord {
    /// `refreshRecord`: adopt the owner's value unless a write runs or a
    /// failure is pending. A confirmed update (the owner's subscription fired)
    /// overrides the failure, and clears it once the value is known; during a
    /// write it only marks the write for a re-read. `external_pending` says
    /// the controller of an external card has a save in flight, which keeps
    /// the failure.
    pub fn refresh(&mut self, read: Option<bool>, confirmed_update: bool, external_pending: bool) {
        if self.busy && confirmed_update {
            self.pending_confirmation = true;
        }
        if !self.busy && (!self.error || confirmed_update) {
            self.confirmed = read;
            if confirmed_update && read.is_some() && !external_pending {
                self.error = false;
            }
        }
    }

    /// The change handler's start: the switch is known and idle. The write
    /// marks the card busy; the caller then runs the owner's setter.
    pub fn begin_change(&mut self) -> bool {
        if self.busy || self.confirmed.is_none() {
            return false;
        }
        self.pending_confirmation = false;
        self.busy = true;
        true
    }

    /// The change handler's end. A boolean confirms; anything else (a setter
    /// that confirmed nothing, a rejection) is a failure. `reread` runs only
    /// when a confirmed update arrived during the write: that reading wins.
    pub fn finish_change(
        &mut self,
        outcome: Result<bool, ()>,
        reread: impl FnOnce() -> Option<bool>,
    ) {
        match outcome {
            Ok(confirmed) => {
                self.confirmed = Some(confirmed);
                self.error = false;
            }
            Err(()) => self.error = true,
        }
        self.busy = false;
        if self.pending_confirmation {
            self.confirmed = reread();
        }
        self.pending_confirmation = false;
    }

    /// `paintCard`.
    pub fn view(&self, external: Option<External>) -> CardView {
        let owner = external.unwrap_or_default();
        let busy = if external.is_some() {
            owner.pending
        } else {
            self.busy
        };
        let failed = self.error || self.live_error || owner.failed;
        let state_key = match self.confirmed {
            None => "unknown",
            Some(true) => "enabled",
            Some(false) => "disabled",
        };
        CardView {
            state: if busy { "busy" } else { state_key },
            error: failed,
            checked: self.confirmed == Some(true),
            disabled: self.confirmed.is_none() || busy,
            busy,
            failed_title: failed,
            state_key,
            failed,
            external: external.is_some(),
        }
    }
}

/// The status line under a card: `Saving… — Enabled — Could not save this
/// setting.` with the busy and failure parts only when they apply.
pub fn status_text(view: &CardView, lang: Lang) -> String {
    let word = |name: &str| t(&format!("{PREFIX}{name}"), lang).into_owned();
    let busy = if view.busy {
        format!("{} — ", word("busy"))
    } else {
        String::new()
    };
    let failed = if view.failed {
        format!(" — {}", word("failed"))
    } else {
        String::new()
    };
    format!("{busy}{}{failed}", word(view.state_key))
}
