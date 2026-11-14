//! The press model of the primary button, shared by everything that drags in
//! move mode (the panels and the minimap frame).
//!
//! egui decides hits once per frame, at the last pointer position of the
//! batch, and drops its candidates when the release is in the same batch, so
//! a whole gesture (press, a move past the click threshold, release) in one
//! batch leaves no trace in `drag_started()` or `clicked()`. The page starts
//! its drag at `pointerdown` instead. This module reads the batch the way the
//! page's listeners would run: the input events in their order, each press
//! owned by whatever the [`Gesture`] finds at the press position *at that
//! moment* (an earlier gesture of the same batch may have moved things).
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

/// What a reader of the batch does with it. [`replay`] calls it in the order
/// of the events, so a step may change what the next press finds.
pub trait Gesture {
    /// What a press can land on.
    type Owner: Clone + Send + Sync + 'static;

    /// Who holds the press when this batch begins, if a frame before it saw
    /// the press go down.
    fn begin(&mut self, _held: Option<&Self::Owner>) {}

    /// What lies at `pos` now.
    fn owner_at(&self, pos: Pos2) -> Self::Owner;

    /// The next thing the button did.
    fn step(&mut self, step: Step<Self::Owner>);
}

/// The press held from an earlier frame, with the pass that last saw it.
#[derive(Clone)]
struct Held<O> {
    owner: O,
    pass: u64,
}

/// Feeds the input events of this frame to `gesture` as [`Step`]s. `key`
/// names the gesture in the context's memory and `seen` says whether the
/// caller takes part in this pass at all.
pub fn replay<G: Gesture>(ui: &egui::Ui, key: Id, seen: bool, gesture: &mut G) {
    let pass = ui.ctx().cumulative_pass_nr();
    let mut held = ui
        .ctx()
        .data(|data| data.get_temp::<Held<G::Owner>>(key))
        .filter(|held| seen && held.pass + 1 == pass)
        .map(|held| held.owner);
    gesture.begin(held.as_ref());
    let mut last = None;
    // Cloned, so the hit tests of the reader do not read the context while
    // the input is borrowed.
    let events = ui.input(|input| input.events.clone());
    for event in &events {
        match event {
            egui::Event::PointerMoved(pos) => {
                if let Some(owner) = &held {
                    gesture.step(Step::Move {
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
                let owner = gesture.owner_at(*pos);
                gesture.step(Step::Press {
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
                    gesture.step(Step::Release {
                        pos: *pos,
                        owner,
                        at_last_pointer: last == Some(*pos),
                    });
                }
                last = Some(*pos);
            }
            egui::Event::WindowFocused(false) => {
                if let Some(owner) = held.take() {
                    gesture.step(Step::Cancel { owner });
                }
            }
            _ => {}
        }
    }
    ui.ctx().data_mut(|data| {
        if let Some(owner) = held {
            data.insert_temp(key, Held { owner, pass });
        } else {
            data.remove::<Held<G::Owner>>(key);
        }
    });
}
