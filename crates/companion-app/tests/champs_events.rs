//! Event dispatch oracle for the Escape path of the augment drawer. It feeds
//! a keydown to the virtual dom the way a renderer does — through the
//! registered listener, without wasm and without a document — so the path the
//! desktop exe takes is exercised on every platform the tests run on.

#[path = "common/event_fakes.rs"]
mod event_fakes;

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

use companion_app::champs::mayhem_hub::DeepDiveDrawer;
use companion_app::champs::{escape, DrawerState};
use companion_app::AppState;
use companion_core::champs_model::AugmentEntry;
use dioxus::document::Document;
use dioxus::html::{Code, HtmlEventConverter, Key, KeyboardData, PlatformEventData};
use dioxus::prelude::*;
use event_fakes::{RecordingDocument, TestKey};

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
    // A teardown is the script that releases one install of the slot; the
    // install script itself also holds a release (of the install before it).
    let is_teardown = |script: &str| {
        script
            .trim_start()
            .starts_with("if (window.__companionEscape?.id ===")
    };
    dom.rebuild_in_place();
    assert!(
        scripts.borrow().iter().all(|script| !is_teardown(script)),
        "a mounted bridge keeps its listener: {:?}",
        scripts.borrow()
    );

    let mut mounted = slot.borrow().expect("the root ran");
    dom.in_scope(ScopeId::APP, || mounted.set(false));
    dom.render_immediate_to_vec();
    let teardowns: Vec<String> = scripts
        .borrow()
        .iter()
        .filter(|script| is_teardown(script))
        .cloned()
        .collect();
    assert_eq!(
        teardowns.len(),
        1,
        "the unmount removes the document listener: {:?}",
        scripts.borrow()
    );
    assert!(
        teardowns[0].contains("window.__companionEscape.release()"),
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
