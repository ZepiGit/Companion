//! Event dispatch oracle for the Escape path of the augment drawer. It feeds
//! a keydown to the virtual dom the way a renderer does — through the
//! registered listener, without wasm and without a document — so the path the
//! desktop exe takes is exercised on every platform the tests run on.

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;
use std::task::{Context, Poll};

use companion_app::champs::mayhem_hub::DeepDiveDrawer;
use companion_app::champs::{escape, DrawerState};
use companion_app::AppState;
use companion_core::champs_model::AugmentEntry;
use dioxus::document::{Document, Eval, EvalError, Evaluator};
use dioxus::html::{
    Code, HasKeyboardData, HtmlEventConverter, Key, KeyboardData, Location, Modifiers,
    ModifiersInteraction, PlatformEventData,
};
use dioxus::prelude::*;

/// The payload this test sends as the platform event.
#[derive(Clone)]
struct TestKey {
    key: Key,
    code: Code,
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

/// `body!` is the one place a converter does real work: the keyboard group
/// reads the test payload, every other event group is never delivered here.
macro_rules! body {
    (convert_keyboard_data, $event:ident) => {
        KeyboardData::new(
            $event
                .downcast::<TestKey>()
                .expect("the test sends a TestKey")
                .clone(),
        )
    };
    ($other:ident, $event:ident) => {{
        let _ = $event;
        unimplemented!("{} is not part of this test", stringify!($other))
    }};
}

/// The renderers install their own `HtmlEventConverter` (the desktop one maps
/// IPC payloads, the web one DOM events). The trait has one method per event
/// group; the event group list is the one the html crate exports.
macro_rules! test_converter {
    (
        enum Event {
            $(
                #[convert = $converter:ident]
                #[events = [
                    $(
                        $( #[$attr:meta] )*
                        $name:ident => $raw:ident,
                    )*
                ]]
                $(#[raw = [$($raw_only:ident),* $(,)?]])?
                $group:ident($data:ident),
            )*
        }
    ) => {
        struct TestConverter;

        impl HtmlEventConverter for TestConverter {
            $(
                fn $converter(&self, event: &PlatformEventData) -> dioxus::html::$data {
                    body!($converter, event)
                }
            )*
        }
    };
}

dioxus::html::with_html_event_groups!(test_converter);

/// Dispatches one keydown to the drawer of a seeded state. Returns the drawer
/// state before and after.
fn press_in_the_drawer(key: Key, code: Code, shown: bool) -> (DrawerState, DrawerState) {
    dioxus::html::set_event_converter(Box::new(TestConverter));
    let slot: Rc<RefCell<Option<AppState>>> = Rc::new(RefCell::new(None));
    let in_slot = slot.clone();
    let mut dom = VirtualDom::new_with_props(
        move |_| {
            let state = use_hook(AppState::new);
            use_context_provider(|| state.clone());
            use_hook({
                let state = state.clone();
                let in_slot = in_slot.clone();
                move || {
                    *in_slot.borrow_mut() = Some(state.clone());
                    if shown {
                        let mut drawer = state.data.champs.drawer;
                        drawer.set(DrawerState {
                            entry: Some(AugmentEntry::default()),
                            key: Some("mode:7:S".to_owned()),
                            hidden: false,
                            open: true,
                            phase: 4,
                            champion_scope: false,
                        });
                    }
                }
            });
            rsx! { DeepDiveDrawer {} }
        },
        (),
    );
    let mutations = dom.rebuild_to_vec();
    let listeners: Vec<_> = mutations
        .edits
        .iter()
        .filter_map(|edit| match edit {
            dioxus::core::Mutation::NewEventListener { name, id } if name == "keydown" => Some(*id),
            _ => None,
        })
        .collect();
    assert_eq!(
        listeners.len(),
        1,
        "the drawer carries one keydown listener"
    );
    let state = slot.borrow().clone().expect("the component ran");
    let before = state.data.champs.drawer.peek().clone();
    let event = Event::new(
        Rc::new(PlatformEventData::new(Box::new(TestKey { key, code }))) as Rc<dyn Any>,
        true,
    );
    dom.runtime().handle_event("keydown", event, listeners[0]);
    let after = state.data.champs.drawer.peek().clone();
    (before, after)
}

/// A document that only writes down the scripts it is asked to evaluate. The
/// returned eval is already finished, like the one of a renderer without a
/// webview.
struct RecordingDocument {
    scripts: Rc<RefCell<Vec<String>>>,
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

/// Hosts the escape bridge of a tab surface that can be taken away again.
#[allow(non_snake_case)]
fn BridgeHost() -> Element {
    let state = use_context::<AppState>();
    escape::use_escape_bridge(state.data.champs.clone());
    rsx! {}
}

#[test]
fn the_escape_listener_is_removed_when_the_tab_surface_goes_away() {
    let scripts = Rc::new(RefCell::new(Vec::<String>::new()));
    let recorded = scripts.clone();
    let slot: Rc<RefCell<Option<Signal<bool>>>> = Rc::new(RefCell::new(None));
    let in_slot = slot.clone();
    let mut dom = VirtualDom::new_with_props(
        move |_| {
            use_context_provider(|| {
                Rc::new(RecordingDocument {
                    scripts: recorded.clone(),
                }) as Rc<dyn Document>
            });
            let state = use_hook(AppState::new);
            use_context_provider(|| state.clone());
            let mounted = use_signal(|| true);
            *in_slot.borrow_mut() = Some(mounted);
            rsx! { if mounted() { BridgeHost {} } }
        },
        (),
    );
    dom.rebuild_in_place();
    assert!(
        scripts
            .borrow()
            .iter()
            .all(|script| !script.contains("abort()")),
        "a mounted bridge keeps its listener: {:?}",
        scripts.borrow()
    );

    let mut mounted = slot.borrow().expect("the root ran");
    dom.in_scope(ScopeId::APP, || mounted.set(false));
    dom.render_immediate_to_vec();
    let teardowns: Vec<String> = scripts
        .borrow()
        .iter()
        .filter(|script| script.contains("abort()"))
        .cloned()
        .collect();
    assert_eq!(
        teardowns.len(),
        1,
        "the unmount removes the document listener: {:?}",
        scripts.borrow()
    );
    assert!(
        teardowns[0].contains("window.__companionEscape"),
        "{}",
        teardowns[0]
    );
}

#[test]
fn escape_pressed_in_the_drawer_closes_it_on_any_renderer() {
    let (before, after) = press_in_the_drawer(Key::Escape, Code::Escape, true);
    assert!(before.is_open());
    assert!(!after.open, "the drawer slides out");
    assert_eq!(after.phase, before.phase + 1, "the delayed hide is armed");
    assert!(!after.hidden, "the aside hides after the transition");
}

#[test]
fn other_keys_and_a_hidden_drawer_leave_the_drawer_alone() {
    let (before, after) = press_in_the_drawer(Key::Tab, Code::Tab, true);
    assert_eq!(before, after, "Tab does not close");
    let (before, after) = press_in_the_drawer(Key::Escape, Code::Escape, false);
    assert!(before.hidden);
    assert_eq!(before, after, "Escape on a hidden drawer changes nothing");
}
