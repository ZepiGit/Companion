//! Event-test doubles shared by the dispatch oracles: the keyboard and
//! mouse payloads a renderer would deliver, and a document that only
//! writes down the scripts it is asked to evaluate. Each test file is its
//! own crate and includes this file as a module, like `dom_lines`; the
//! `HtmlEventConverter` itself stays in each file, because the two
//! converters differ in the groups they serve (one also serves the mouse).

#![allow(dead_code)]

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;
use std::task::{Context, Poll};

use dioxus::document::{Document, Eval, EvalError, Evaluator};
use dioxus::html::geometry::{ClientPoint, ElementPoint, PagePoint, ScreenPoint};
use dioxus::html::input_data::{MouseButton, MouseButtonSet};
use dioxus::html::{
    Code, HasKeyboardData, HasMouseData, InteractionElementOffset, InteractionLocation, Key,
    Location, Modifiers, ModifiersInteraction, PointerInteraction,
};
use dioxus::prelude::*;

/// The payload a test sends as a keyboard event.
#[derive(Clone)]
pub struct TestKey {
    pub key: Key,
    pub code: Code,
}

impl ModifiersInteraction for TestKey {
    fn modifiers(&self) -> Modifiers {
        Modifiers::empty()
    }
}

impl HasKeyboardData for TestKey {
    fn key(&self) -> Key {
        self.key.clone()
    }
    fn code(&self) -> Code {
        self.code
    }
    fn location(&self) -> Location {
        Location::Standard
    }
    fn is_auto_repeating(&self) -> bool {
        false
    }
    fn is_composing(&self) -> bool {
        false
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The payload of the click: no handler under test reads it.
pub struct TestMouse;

impl ModifiersInteraction for TestMouse {
    fn modifiers(&self) -> Modifiers {
        Modifiers::empty()
    }
}

impl InteractionLocation for TestMouse {
    fn client_coordinates(&self) -> ClientPoint {
        ClientPoint::new(0.0, 0.0)
    }
    fn screen_coordinates(&self) -> ScreenPoint {
        ScreenPoint::new(0.0, 0.0)
    }
    fn page_coordinates(&self) -> PagePoint {
        PagePoint::new(0.0, 0.0)
    }
}

impl InteractionElementOffset for TestMouse {
    fn element_coordinates(&self) -> ElementPoint {
        ElementPoint::new(0.0, 0.0)
    }
}

impl PointerInteraction for TestMouse {
    fn trigger_button(&self) -> Option<MouseButton> {
        Some(MouseButton::Primary)
    }
    fn held_buttons(&self) -> MouseButtonSet {
        MouseButtonSet::empty()
    }
}

impl HasMouseData for TestMouse {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// A document that only writes down the scripts it is asked to evaluate.
/// The returned eval is already finished, like the one of a renderer
/// without a webview.
pub struct RecordingDocument {
    pub scripts: Rc<RefCell<Vec<String>>>,
}

struct FinishedEval;

impl Evaluator for FinishedEval {
    fn send(&self, _: serde_json::Value) -> Result<(), EvalError> {
        Err(EvalError::Finished)
    }
    fn poll_recv(&mut self, _: &mut Context<'_>) -> Poll<Result<serde_json::Value, EvalError>> {
        Poll::Ready(Err(EvalError::Finished))
    }
    fn poll_join(&mut self, _: &mut Context<'_>) -> Poll<Result<serde_json::Value, EvalError>> {
        Poll::Ready(Err(EvalError::Finished))
    }
}

impl Document for RecordingDocument {
    fn eval(&self, js: String) -> Eval {
        self.scripts.borrow_mut().push(js);
        let owner = Owner::<UnsyncStorage>::default();
        let evaluator: Box<dyn Evaluator> = Box::new(FinishedEval);
        Eval::new(owner.insert(evaluator))
    }
}

/// The elements that listen for one event, by the id the runtime dispatches
/// to: the `NewEventListener` edits of a first render.
pub fn listeners_of(dom: &mut VirtualDom, event: &str) -> Vec<dioxus::core::ElementId> {
    dom.rebuild_to_vec()
        .edits
        .iter()
        .filter_map(|edit| match edit {
            dioxus::core::Mutation::NewEventListener { name, id } if name == event => Some(*id),
            _ => None,
        })
        .collect()
}
