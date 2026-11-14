//! The press model of the primary button, shared by everything that drags in
//! move mode (the panels and the minimap frame).
//!
//! egui decides hits once per frame, at the last pointer position of the
//! batch, and drops its candidates when the release is in the same batch, so
//! a whole gesture (press, a move past the click threshold, release) in one
//! batch leaves no trace in `drag_started()` or `clicked()`. The page starts
//! its drag at `pointerdown` instead. This module reads the batch the way the
//! page's listeners would run: the input events in their order, each press
//! owned by whatever the caller finds at the press position.
//!
//! - A release goes to the owner of its press, wherever it lands.
//! - A lost focus cancels the press like `pointercancel`; what follows it
//!   belongs to a new gesture.
//! - A pointer that only leaves the window keeps its press: the page holds
//!   the pointer with `setPointerCapture` and the drag goes on.
//! - A press is kept across frames only while the caller saw every pass of
//!   it. A pass without the caller (move mode over, the thing gone) lets it
//!   go, so a release that never comes cannot hold a gesture for ever.

use egui::{Id, Pos2};

/// One thing the primary button did, in the order the batch holds them.
#[derive(Clone, Debug, PartialEq)]
pub enum Step<O> {
    /// The button went down at `pos`; `owner` is what was there. A press
    /// that arrives while an earlier one is held replaces it: that earlier
    /// release never came.
    Press { pos: Pos2, owner: O },
    /// The pointer moved to `pos` while `owner` holds the press.
    Move { pos: Pos2, owner: O },
    /// The button went up at `pos`; `owner` is who held the press.
    /// `at_last_pointer` says the batch already had the pointer at `pos`, so
    /// no move to it is missing (the browser moves to the release point
    /// before it fires `pointerup`).
    Release {
        pos: Pos2,
        owner: O,
        at_last_pointer: bool,
    },
    /// Focus was lost while `owner` held the press.
    Cancel { owner: O },
}

/// The steps of one batch.
#[derive(Clone, Debug, PartialEq)]
pub struct Replay<O> {
    /// Who held a press from an earlier frame when this batch began.
    pub held: Option<O>,
    pub steps: Vec<Step<O>>,
}

/// The press held from an earlier frame, with the pass that last saw it.
#[derive(Clone)]
struct Held<O> {
    owner: O,
    pass: u64,
}

/// Turns the input events of this frame into [`Step`]s. `key` names the
/// gesture in the context's memory, `seen` says whether the caller takes part
/// in this pass at all, and `owner_at` finds what a press at a position
/// lands on, against the layout of this frame.
pub fn replay<O>(ui: &egui::Ui, key: Id, seen: bool, owner_at: impl Fn(Pos2) -> O) -> Replay<O>
where
    O: Clone + Send + Sync + 'static,
{
    let pass = ui.ctx().cumulative_pass_nr();
    let mut held = ui
        .ctx()
        .data(|data| data.get_temp::<Held<O>>(key))
        .filter(|held| seen && held.pass + 1 == pass)
        .map(|held| held.owner);
    let began = held.clone();
    let mut steps = Vec::new();
    let mut last = None;
    // Cloned, so the hit tests of the caller do not read the context while
    // the input is borrowed.
    let events = ui.input(|input| input.events.clone());
    for event in &events {
        match event {
            egui::Event::PointerMoved(pos) => {
                if let Some(owner) = &held {
                    steps.push(Step::Move {
                        pos: *pos,
                        owner: owner.clone(),
                    });
                }
                last = Some(*pos);
            }
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                ..
            } => {
                let owner = owner_at(*pos);
                steps.push(Step::Press {
                    pos: *pos,
                    owner: owner.clone(),
                });
                held = Some(owner);
                last = Some(*pos);
            }
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                ..
            } => {
                if let Some(owner) = held.take() {
                    steps.push(Step::Release {
                        pos: *pos,
                        owner,
                        at_last_pointer: last == Some(*pos),
                    });
                }
                last = Some(*pos);
            }
            egui::Event::WindowFocused(false) => {
                if let Some(owner) = held.take() {
                    steps.push(Step::Cancel { owner });
                }
            }
            _ => {}
        }
    }
    ui.ctx().data_mut(|data| {
        if let Some(owner) = held {
            data.insert_temp(key, Held { owner, pass });
        } else {
            data.remove::<Held<O>>(key);
        }
    });
    Replay { held: began, steps }
}
