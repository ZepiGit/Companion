//! The master switch, the move-overlay and preview buttons and the
//! `move-mode` event of ui/overlay-cards.js (`paintControls`,
//! `canChangeAction`, `changeAction`, the master change handler and the
//! `overlayControl.onChange` listener).
//!
//! The revision-guarded master state is [`OverlayControl`]; this model adds
//! what the page does around it: the busy flags, the action sequence that
//! drops a reply the master or a newer action overtook, and the shown
//! preview and move state. Replies are applied only while they are still the
//! newest of their kind, `Ok` and `Err` alike.

use serde_json::Value;

use crate::overlay_control::{OverlayControl, SaveTicket};

/// The two actions of the control row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionKind {
    Move,
    Preview,
}

impl ActionKind {
    /// The command the action runs.
    // Replay/test support kept out of the shipped build.
    #[cfg(any(test, feature = "test-support"))]
    pub fn command(self) -> &'static str {
        match self {
            ActionKind::Move => "set_overlay_move_mode",
            ActionKind::Preview => "preview_overlay",
        }
    }

    /// The arguments of the command for the wanted state.
    pub fn args(self, desired: bool) -> Value {
        match self {
            ActionKind::Move => serde_json::json!({ "enable": desired }),
            ActionKind::Preview => serde_json::json!({ "show": desired }),
        }
    }
}

/// One started action: what it wants, and the guards its reply is checked
/// against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActionTicket {
    pub kind: ActionKind,
    /// The state the action asks for.
    pub desired: bool,
    sequence: u64,
    revision: i64,
}

/// What the control row paints.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControlsView {
    pub toggle_checked: bool,
    pub toggle_disabled: bool,
    pub toggle_busy: bool,
    pub status_key: &'static str,
    /// `data-error` of the status line; absent until the cards are bound.
    pub status_error: Option<bool>,
    pub preview_disabled: bool,
    pub preview_key: &'static str,
    pub move_disabled: bool,
    pub move_key: &'static str,
    /// The calibration buttons of the timers and heal cards follow the move
    /// action.
    pub minimap_disabled: bool,
    pub relic_open_disabled: bool,
}

#[derive(Clone, Debug)]
pub struct ControlModel {
    pub control: OverlayControl,
    bound: bool,
    preview_on: bool,
    move_on: bool,
    master_busy: bool,
    action_busy: bool,
    action_error: bool,
    global_error: bool,
    action_sequence: u64,
    master_revision: i64,
}

impl Default for ControlModel {
    fn default() -> Self {
        Self::new()
    }
}

impl ControlModel {
    pub fn new() -> Self {
        Self {
            control: OverlayControl::new(),
            bound: false,
            preview_on: false,
            move_on: false,
            master_busy: false,
            action_busy: false,
            action_error: false,
            global_error: false,
            action_sequence: 0,
            master_revision: -1,
        }
    }

    pub fn is_bound(&self) -> bool {
        self.bound
    }

    pub fn move_on(&self) -> bool {
        self.move_on
    }

    /// `bind()`: the page starts listening to the master state; the listener
    /// runs once at registration with what is known.
    pub fn bind(&mut self) {
        self.bound = true;
        self.on_control_change();
    }

    /// The `onChange` listener of the control: a new revision cancels the
    /// action in flight, and a master that is off clears the preview and the
    /// move state. Runs only while the cards are bound.
    fn on_control_change(&mut self) {
        if !self.bound {
            return;
        }
        if let Some(snapshot) = self.control.get() {
            if snapshot.revision != self.master_revision {
                self.master_revision = snapshot.revision;
                self.action_sequence += 1;
                self.action_busy = false;
            }
        }
        if !self.control.is_enabled() {
            self.preview_on = false;
            self.move_on = false;
        }
    }

    /// Runs the listener when the control notified its listeners while
    /// `run` ran.
    fn observing<R>(&mut self, run: impl FnOnce(&mut OverlayControl) -> R) -> R {
        let before = self.control.emissions();
        let result = run(&mut self.control);
        if self.control.emissions() != before {
            self.on_control_change();
        }
        result
    }

    /// An `overlay-control` event or any other snapshot offered to the
    /// control. Returns whether the snapshot was newer and taken.
    pub fn accept(&mut self, value: &Value) -> bool {
        self.observing(|control| control.accept(value))
    }

    /// The reply to the initial `get_overlay_control`.
    pub fn hydrate(&mut self, result: Result<&Value, &str>) {
        self.observing(|control| control.hydrate(result));
    }

    /// The master switch was changed: start the save, unless one runs or the
    /// state is still unknown.
    pub fn begin_master(&mut self) -> Option<SaveTicket> {
        if self.master_busy || self.control.get().is_none() {
            return None;
        }
        self.master_busy = true;
        self.action_error = false;
        Some(self.control.begin_save())
    }

    /// The reply to the save. A stale reply changes nothing; a failure that is
    /// still the newest stays visible.
    pub fn finish_master(
        &mut self,
        ticket: SaveTicket,
        result: Result<Value, String>,
    ) -> Result<(), String> {
        let outcome = self.observing(|control| control.finish_save(ticket, result));
        self.master_busy = false;
        outcome
    }

    /// `canChangeAction`: the master is on and idle, no action runs, and the
    /// preview needs no running game.
    pub fn can_change(&self, kind: ActionKind, in_game: bool) -> bool {
        self.bound
            && self.control.is_enabled()
            && !self.master_busy
            && !self.action_busy
            && (kind != ActionKind::Preview || !in_game)
    }

    /// `changeAction`: start the action, which asks for the opposite of the
    /// shown state.
    pub fn begin_action(&mut self, kind: ActionKind, in_game: bool) -> Option<ActionTicket> {
        if !self.can_change(kind, in_game) {
            return None;
        }
        let desired = !match kind {
            ActionKind::Preview => self.preview_on,
            ActionKind::Move => self.move_on,
        };
        self.action_sequence += 1;
        let revision = self.control.get().map_or(-1, |snapshot| snapshot.revision);
        self.action_busy = true;
        self.action_error = false;
        Some(ActionTicket {
            kind,
            desired,
            sequence: self.action_sequence,
            revision,
        })
    }

    /// The reply to the action. It applies only while it is the newest action,
    /// the master revision did not move and the master is still on. A failure
    /// is shown while its action is the newest; the error text is handed back
    /// for the diagnostic log.
    pub fn finish_action(
        &mut self,
        ticket: ActionTicket,
        result: Result<(), String>,
    ) -> Option<String> {
        let current = ticket.sequence == self.action_sequence;
        let mut report = None;
        match result {
            Ok(()) => {
                let same_master = self
                    .control
                    .get()
                    .is_some_and(|snapshot| snapshot.revision == ticket.revision);
                if current && same_master && self.control.is_enabled() {
                    match ticket.kind {
                        ActionKind::Preview => self.preview_on = ticket.desired,
                        ActionKind::Move => self.move_on = ticket.desired,
                    }
                }
            }
            Err(error) => {
                if current {
                    self.action_error = true;
                    report = Some(error);
                }
            }
        }
        if current {
            self.action_busy = false;
        }
        report
    }

    /// The `move-mode` event: the overlay left or entered move mode on its
    /// own. Only a boolean counts, and only while the master is on and idle.
    pub fn move_mode(&mut self, payload: &Value) {
        if !self.bound {
            return;
        }
        let Some(on) = payload.get("on").and_then(Value::as_bool) else {
            return;
        };
        self.move_on = self.control.is_enabled() && !self.master_busy && on;
    }

    /// A write of one of the global details failed (the opacity slider) or
    /// recovered.
    pub fn set_global_error(&mut self, failed: bool) {
        self.global_error = failed;
    }

    /// `paintControls`. Before the binding the controls show their initial
    /// markup: disabled and waiting.
    pub fn view(&self, in_game: bool) -> ControlsView {
        if !self.bound {
            return ControlsView {
                toggle_checked: false,
                toggle_disabled: true,
                toggle_busy: false,
                status_key: "settings.overlay.loading",
                status_error: None,
                preview_disabled: true,
                preview_key: "settings.preview",
                move_disabled: true,
                move_key: "settings.move",
                // The minimap button is created enabled and only disabled by
                // the first paint; the heal card's is created disabled.
                minimap_disabled: false,
                relic_open_disabled: true,
            };
        }
        let known = self.control.get().is_some();
        let enabled = self.control.is_enabled();
        let control_error = self.control.get_error().is_some();
        let status_key = if control_error {
            if known {
                "settings.overlay.failed"
            } else {
                "settings.overlay.unavailable"
            }
        } else if self.master_busy {
            "settings.overlay.saving"
        } else if self.action_error {
            "settings.overlay.actionFailed"
        } else if self.global_error {
            // The key the cards use for a failed write.
            "settings.overlay.cards.failed"
        } else if !known {
            "settings.overlay.loading"
        } else if enabled {
            "settings.overlay.enabled"
        } else {
            "settings.overlay.disabled"
        };
        let move_disabled = !self.can_change(ActionKind::Move, in_game);
        ControlsView {
            toggle_checked: enabled,
            toggle_disabled: !known || self.master_busy,
            toggle_busy: self.master_busy,
            status_key,
            status_error: Some(control_error || self.action_error || self.global_error),
            preview_disabled: !self.can_change(ActionKind::Preview, in_game),
            preview_key: if self.preview_on {
                "settings.previewHide"
            } else {
                "settings.preview"
            },
            move_disabled,
            move_key: if self.move_on {
                "settings.moveSave"
            } else {
                "settings.move"
            },
            minimap_disabled: move_disabled,
            relic_open_disabled: move_disabled,
        }
    }
}
