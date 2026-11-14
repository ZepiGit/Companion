//! The loading-screen card: the window switch, the two live-page switches and
//! the manual calibration controls (`bindLiveSettings`, the loading-screen
//! hydration of `bind()` and the calibration block of ui/loading-view.js).
//!
//! The backend answers both switches; the page shows what it confirmed and
//! never guesses. The live switches form one transaction: the second one is
//! locked while the first runs, and turning the live page off turns the
//! live-only switch off with it.

use serde_json::Value;

use crate::overlay::loadscreen::Calibration;

use super::card::CardRecord;

/// What the two live switches paint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveView {
    pub live_checked: bool,
    pub live_disabled: bool,
    pub only_checked: bool,
    pub only_disabled: bool,
    /// Both switches are `aria-busy` while a request runs.
    pub busy: bool,
    /// The failing switch carries the failure as its title until the next
    /// confirmed write.
    pub live_title: bool,
    pub only_title: bool,
}

/// One started live write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveWrite {
    /// `true` for the live-page switch, `false` for live-only.
    pub parent: bool,
    pub desired: bool,
    token: u64,
}

impl LiveWrite {
    /// The command the write runs.
    pub fn command(&self) -> &'static str {
        if self.parent {
            "set_loadscreen_live_enabled"
        } else {
            "set_loadscreen_live_only_enabled"
        }
    }
}

#[derive(Clone, Debug, Default)]
struct Live {
    enabled: Option<bool>,
    exclusive: Option<bool>,
    busy: bool,
    hydrated: bool,
    request: bool,
    write: Option<u64>,
    title_live: bool,
    title_only: bool,
}

#[derive(Clone, Debug, Default)]
pub struct LoadscreenModel {
    /// The loading-screen window switch; unknown until the backend answered.
    pub enabled: Option<bool>,
    /// A hydration request is in flight.
    enabled_request: bool,
    /// Counts the hydrations and the writes of the window switch: a reply
    /// whose number is not the newest is dropped.
    hydration: u64,
    live: Live,
    next_write: u64,
    /// The `loading-view:enabled-changed` notifications the live page switch
    /// raised, in order. The live page listens to them.
    events: Vec<bool>,
}

fn boolean(value: &Value) -> Option<bool> {
    value.as_bool()
}

impl LoadscreenModel {
    /// The first step of the window switch's hydration at the binding. Returns
    /// the number the reply carries, or `None` when the state is known or a
    /// request already runs.
    pub fn begin_enabled_hydration(&mut self) -> Option<u64> {
        if self.enabled.is_some() || self.enabled_request {
            return None;
        }
        self.hydration += 1;
        self.enabled_request = true;
        Some(self.hydration)
    }

    /// The reply to the window switch's hydration. A boolean is the state;
    /// anything else, or a failure, keeps it unknown and marks the card
    /// failed. A reply a write overtook is dropped. Returns the error to log.
    pub fn finish_enabled_hydration(
        &mut self,
        record: &mut CardRecord,
        number: u64,
        reply: Result<&Value, &str>,
    ) -> Option<String> {
        let current = number == self.hydration;
        let mut report = None;
        if current {
            match reply.map(boolean) {
                Ok(Some(value)) => {
                    self.enabled = Some(value);
                    record.refresh(self.enabled, true, false);
                }
                Ok(None) => {
                    record.error = true;
                    record.refresh(self.enabled, true, false);
                    report = Some("Invalid loading overlay setting".to_owned());
                }
                Err(error) => {
                    record.error = true;
                    record.refresh(self.enabled, true, false);
                    report = Some(error.to_owned());
                }
            }
        }
        // The request is over whether or not its reply still counts.
        self.enabled_request = false;
        report
    }

    /// The window switch's write starts: it invalidates a hydration that is
    /// still on its way.
    pub fn begin_enabled_write(&mut self) {
        self.hydration += 1;
    }

    /// The write was confirmed by the backend.
    pub fn enabled_confirmed(&mut self, value: bool) {
        self.enabled = Some(value);
    }

    /// The first step of the live switches' hydration. `false` when they are
    /// known or a request already runs.
    pub fn begin_live_hydration(&mut self) -> bool {
        if self.live.hydrated || self.live.request {
            return false;
        }
        self.live.busy = true;
        self.live.request = true;
        true
    }

    /// The reply to both live getters. Both must be booleans; live-only is
    /// meaningful only while the live page is on. Returns the error to log.
    pub fn finish_live_hydration(
        &mut self,
        record: &mut CardRecord,
        reply: Result<(&Value, &Value), &str>,
    ) -> Option<String> {
        let mut report = None;
        match reply {
            Ok((on, just_live)) => match (boolean(on), boolean(just_live)) {
                (Some(on), Some(just_live)) => {
                    self.live.enabled = Some(on);
                    self.live.exclusive = Some(on && just_live);
                    self.live.hydrated = true;
                    record.live_error = false;
                }
                _ => {
                    record.live_error = true;
                    report = Some("Invalid loading live settings".to_owned());
                }
            },
            Err(error) => {
                record.live_error = true;
                report = Some(error.to_owned());
            }
        }
        self.live.busy = false;
        self.live.request = false;
        report
    }

    /// One of the live switches was changed. `None` when the change is
    /// ignored: a request runs, the state is unknown, or live-only is changed
    /// while the live page is off.
    pub fn begin_live_change(&mut self, parent: bool, desired: bool) -> Option<LiveWrite> {
        let live = &mut self.live;
        if live.busy
            || live.enabled.is_none()
            || live.exclusive.is_none()
            || (!parent && live.enabled != Some(true))
        {
            return None;
        }
        self.next_write += 1;
        live.write = Some(self.next_write);
        live.busy = true;
        Some(LiveWrite {
            parent,
            desired,
            token: self.next_write,
        })
    }

    /// The reply to a live write. Returns the error to log.
    pub fn finish_live_change(
        &mut self,
        record: &mut CardRecord,
        write: LiveWrite,
        result: Result<(), String>,
    ) -> Option<String> {
        if self.live.write != Some(write.token) {
            return None;
        }
        let mut report = None;
        match result {
            Ok(()) => {
                if write.parent {
                    self.live.enabled = Some(write.desired);
                    if !write.desired {
                        self.live.exclusive = Some(false);
                    }
                } else {
                    self.live.exclusive = Some(write.desired);
                }
                self.live.title_live = false;
                self.live.title_only = false;
                record.live_error = false;
                if write.parent {
                    self.events.push(write.desired);
                }
            }
            Err(error) => {
                if write.parent {
                    self.live.title_live = true;
                } else {
                    self.live.title_only = true;
                }
                record.live_error = true;
                report = Some(error);
            }
        }
        self.live.write = None;
        self.live.busy = false;
        report
    }

    /// `paint` of `bindLiveSettings`.
    pub fn live_view(&self) -> LiveView {
        let live = &self.live;
        LiveView {
            live_checked: live.enabled == Some(true),
            live_disabled: live.busy || live.enabled.is_none(),
            only_checked: live.enabled == Some(true) && live.exclusive == Some(true),
            only_disabled: live.busy || live.enabled != Some(true) || live.exclusive.is_none(),
            busy: live.busy,
            live_title: live.title_live,
            only_title: live.title_only,
        }
    }

    /// The `loading-view:enabled-changed` notifications since the last call.
    pub fn take_events(&mut self) -> Vec<bool> {
        std::mem::take(&mut self.events)
    }
}

/// One of the three calibration ranges.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

pub const SCALE: Range = Range {
    min: 25.0,
    max: 200.0,
    step: 1.0,
};
pub const OFFSET: Range = Range {
    min: -50.0,
    max: 50.0,
    step: 0.5,
};

/// A number as a JS `String(number)` prints it for the values of these
/// controls (no exponent, no negative zero).
pub fn js_number(value: f64) -> String {
    if value == 0.0 {
        "0".to_owned()
    } else {
        value.to_string()
    }
}

/// The percent label next to a control.
pub fn output_text(value: f64) -> String {
    format!("{}%", js_number(value))
}

/// The stored calibration, read the way `LolData.loadingCalibration` reads
/// it: every number clamped into its range, every non-number at its default.
pub fn read(stored: Option<&str>) -> Calibration {
    Calibration::from_pref(stored)
}

/// What `JSON.stringify` writes for a calibration: the switch and the three
/// numbers in this order, integers without a fraction.
pub fn save_text(enabled: bool, scale: f64, x: f64, y: f64) -> String {
    format!(
        "{{\"enabled\":{enabled},\"scale\":{},\"x\":{},\"y\":{}}}",
        js_number(scale),
        js_number(x),
        js_number(y)
    )
}

/// One rectangle of the calibration preview.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreviewRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub fill: &'static str,
    /// The card outline; the track on its left edge has none.
    pub stroke: Option<&'static str>,
}

pub const PREVIEW_VIEW_BOX: &str = "0 0 320 180";

/// The ten cards of the preview, each followed by the accent track at its left
/// edge, scaled and shifted by the calibration when it is on.
pub fn preview(calibration: &Calibration) -> Vec<PreviewRect> {
    let scale = if calibration.enabled {
        calibration.scale / 100.0
    } else {
        1.0
    };
    let dx = if calibration.enabled {
        calibration.x * 3.2
    } else {
        0.0
    };
    let dy = if calibration.enabled {
        calibration.y * 1.8
    } else {
        0.0
    };
    let mut rects = Vec::with_capacity(20);
    for row in [11.375, 98.75] {
        for column in 0..5 {
            let x = (160.0 + (39.5 + f64::from(column) * 49.375 - 160.0) * scale) + dx;
            let y = (90.0 + (row - 90.0) * scale) + dy;
            let height = 62.75 * scale;
            rects.push(PreviewRect {
                x,
                y,
                width: 42.125 * scale,
                height,
                fill: "none",
                stroke: Some("var(--line-strong)"),
            });
            rects.push(PreviewRect {
                x,
                y,
                width: 6.5 * scale,
                height,
                fill: "var(--text)",
                stroke: None,
            });
        }
    }
    rects
}
