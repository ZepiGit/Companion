//! The preflight checklist at the top of the overlay settings
//! (`paintPreflight` of ui/overlay-cards.js): how many modules are on, how
//! many panels need a held key, whether a fullscreen conflict was seen, and
//! what that adds up to.

use crate::i18n::{t, Lang};

/// One row of the checklist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    /// The row asks for a look: shown as `CHECK` instead of `OK`.
    warn: bool,
    /// The dictionary key of the sentence; `{n}` stands for the row's count.
    /// Rows whose sentence carries no `{n}` (the fullscreen row) keep 0.
    key: &'static str,
    count: usize,
}

impl Row {
    /// The class of the chip: `state-chip state-chip--warn` or `--ok`.
    pub fn chip_class(&self) -> &'static str {
        if self.warn {
            "state-chip state-chip--warn"
        } else {
            "state-chip state-chip--ok"
        }
    }

    pub fn chip_key(&self) -> &'static str {
        if self.warn {
            "settings.preflight.check"
        } else {
            "settings.preflight.ok"
        }
    }

    /// The sentence with its count.
    pub fn text(&self, lang: Lang) -> String {
        t(self.key, lang).replace("{n}", &self.count.to_string())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preflight {
    pub modules: Row,
    pub hold: Row,
    pub fullscreen: Row,
    /// The "Change" button of the hold row is shown only while a panel needs a key.
    pub change_hidden: bool,
    /// The overlays will show in the next game.
    will_show: bool,
}

impl Preflight {
    /// The class of the result line.
    pub fn result_class(&self) -> &'static str {
        if self.will_show {
            "preflight-status"
        } else {
            "preflight-status off"
        }
    }

    pub fn result_key(&self) -> &'static str {
        if self.will_show {
            "settings.preflight.willShow"
        } else {
            "settings.preflight.willNot"
        }
    }
}

/// The checklist for `modules` enabled modules, `hold` panels in hold mode,
/// the fullscreen hint and the master state.
pub fn preflight(modules: usize, hold: usize, fullscreen: bool, master_on: bool) -> Preflight {
    Preflight {
        modules: Row {
            warn: modules == 0,
            key: if modules > 0 {
                "settings.preflight.modules"
            } else {
                "settings.preflight.modulesOff"
            },
            count: modules,
        },
        hold: Row {
            warn: hold > 0,
            key: if hold > 0 {
                "settings.preflight.hold"
            } else {
                "settings.preflight.holdAlways"
            },
            count: hold,
        },
        fullscreen: Row {
            warn: fullscreen,
            key: if fullscreen {
                "settings.preflight.fullscreenWarn"
            } else {
                "settings.preflight.fullscreenOk"
            },
            count: 0,
        },
        change_hidden: hold == 0,
        will_show: master_on && modules > 0 && !fullscreen,
    }
}
