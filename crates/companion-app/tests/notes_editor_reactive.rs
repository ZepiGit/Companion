//! Drive the real editor through DOM events, holding each submitted write
//! until the test explicitly acknowledges or rejects it.

#[path = "common/event_fakes.rs"]
mod event_fakes;

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;
use std::task::{Poll, Waker};

use companion_app::champs::detail::notes::{ChampionNotesEditor, NotesEdit, SaveResult};
use companion_core::i18n::Lang;
use companion_core::notes::{ChampionNote, ChampionNotesDocument, NoteError};
use dioxus::core::{DynamicNode, ElementId, TemplateAttribute, TemplateNode};
use dioxus::html::{FileData, FormData, FormValue, HasFileData, HasFormData, MouseData};
use dioxus::prelude::*;
use event_fakes::TestMouse;

#[derive(Clone)]
struct Input(String);

impl HasFileData for Input {
    fn files(&self) -> Vec<FileData> {
        Vec::new()
    }
}

impl HasFormData for Input {
    fn value(&self) -> String {
        self.0.clone()
    }

    fn valid(&self) -> bool {
        true
    }

    fn values(&self) -> Vec<(String, FormValue)> {
        Vec::new()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

macro_rules! body {
    (convert_form_data, $event:ident) => {
        FormData::new($event.downcast::<Input>().unwrap().clone())
    };
    (convert_mouse_data, $event:ident) => {{
        let _ = $event;
        MouseData::new(TestMouse)
    }};
    ($other:ident, $event:ident) => {{
        let _ = $event;
        unimplemented!("{} is not part of this test", stringify!($other))
    }};
}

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

fn ahri_note() -> ChampionNote {
    ChampionNotesDocument::empty()
        .set_build(103, Some("Stored A build"))
        .unwrap()
        .set_strategy(103, Some("Stored A strategy"))
        .unwrap()
        .set_matchup(103, 157, Some("Stored matchup"))
        .unwrap()
        .get(103)
        .unwrap()
}

#[derive(Default)]
struct Writes {
    submitted: Vec<NotesEdit>,
    reply: Option<Result<(), NoteError>>,
    waker: Option<Waker>,
}

struct Rig {
    dom: VirtualDom,
    champion: Signal<i64>,
    writes: Rc<RefCell<Writes>>,
}

// Static HTML ids live in the RSX templates, not the listener mutations.
fn element(dom: &VirtualDom, node: &VNode, wanted: &str) -> Option<ElementId> {
    for (index, path) in node.template.attr_paths.iter().enumerate() {
        let mut current = &node.template.roots[path[0] as usize];
        for &step in &path[1..] {
            let TemplateNode::Element { children, .. } = current else {
                return None;
            };
            current = &children[step as usize];
        }
        if let TemplateNode::Element { attrs, .. } = current {
            if attrs.iter().any(|attr| matches!(attr, TemplateAttribute::Static { name: "id", value, .. } if *value == wanted)) {
                return node.mounted_dynamic_attribute(index, dom);
            }
        }
    }
    node.dynamic_nodes
        .iter()
        .enumerate()
        .find_map(|(index, child)| match child {
            DynamicNode::Component(component) => {
                let scope = component.mounted_scope(index, node, dom)?;
                element(dom, scope.try_root_node()?, wanted)
            }
            DynamicNode::Fragment(children) => children
                .iter()
                .find_map(|child| element(dom, child, wanted)),
            _ => None,
        })
}

impl Rig {
    fn new() -> Self {
        dioxus::html::set_event_converter(Box::new(TestConverter));
        let champion_slot = Rc::new(RefCell::new(None));
        let writes = Rc::new(RefCell::new(Writes::default()));
        let host_champion = champion_slot.clone();
        let host_writes = writes.clone();
        let mut dom = VirtualDom::new_with_props(
            move |_| {
                let champion = use_signal(|| 103);
                *host_champion.borrow_mut() = Some(champion);
                let current = champion();
                let writes = host_writes.clone();
                let on_apply = use_callback(move |edit: NotesEdit| -> SaveResult {
                    writes.borrow_mut().submitted.push(edit);
                    let writes = writes.clone();
                    Box::pin(std::future::poll_fn(move |cx| {
                        let mut writes = writes.borrow_mut();
                        if let Some(result) = writes.reply.take() {
                            Poll::Ready(result)
                        } else {
                            writes.waker = Some(cx.waker().clone());
                            Poll::Pending
                        }
                    }))
                });
                rsx! {
                    ChampionNotesEditor {
                        champion_id: current,
                        stored: (current == 103).then(ahri_note),
                        malformed: false,
                        enemies: vec![(86, "Garen".into()), (103, "Ahri".into()), (157, "Yasuo".into())],
                        lang: Lang::En,
                        on_apply,
                    }
                }
            },
            (),
        );
        dom.rebuild_to_vec();
        let mut rig = Self {
            dom,
            champion: champion_slot.borrow().expect("host mounted"),
            writes,
        };
        rig.refresh();
        rig
    }

    fn refresh(&mut self) {
        // Prop change, switch effect, and the render of the restored draft.
        for _ in 0..6 {
            self.dom.render_immediate_to_vec();
        }
    }

    fn html(&self) -> String {
        dioxus_ssr::render(&self.dom)
    }

    fn dispatch(&mut self, name: &str, id: &str, data: Box<dyn Any>) {
        let target = element(&self.dom, self.dom.base_scope().root_node(), id)
            .unwrap_or_else(|| panic!("missing {id}: {}", self.html()));
        let event = Event::new(Rc::new(PlatformEventData::new(data)) as Rc<dyn Any>, true);
        self.dom.runtime().handle_event(name, event, target);
        self.refresh();
    }

    fn click(&mut self, id: &str) {
        self.dispatch("click", id, Box::new(TestMouse));
    }

    fn open_general(&mut self) {
        self.click(if (self.champion)() == 103 {
            "note-edit"
        } else {
            "note-new"
        });
        assert!(self.html().contains("id=\"note-build\""), "{}", self.html());
    }

    fn type_text(&mut self, id: &str, text: &str) {
        self.dispatch("input", id, Box::new(Input(text.into())));
    }

    fn settle(&mut self, result: Result<(), NoteError>) {
        let mut writes = self.writes.borrow_mut();
        writes.reply = Some(result);
        writes
            .waker
            .take()
            .expect("save awaiting its ticket")
            .wake();
        drop(writes);
        self.refresh();
        assert!(self.writes.borrow().reply.is_none(), "ticket not consumed");
    }

    fn set_champion(&mut self, champion: i64) {
        self.champion.set(champion);
        self.refresh();
    }
}

#[test]
fn a_late_ack_leaves_newer_text_unsaved_and_ready_for_its_own_save() {
    let mut rig = Rig::new();
    rig.open_general();
    rig.type_text("note-build", "Build A");
    rig.click("note-save");
    rig.type_text("note-build", "Build B");
    rig.settle(Ok(()));
    let html = rig.html();
    assert!(
        html.contains("id=\"note-build\"") && html.contains("Build B"),
        "{html}"
    );
    assert_eq!(
        rig.writes.borrow().submitted,
        [NotesEdit::General {
            champion_id: 103,
            build: Some("Build A".into()),
            strategy: Some("Stored A strategy".into()),
        }]
    );
    rig.click("note-save");
    assert!(
        matches!(rig.writes.borrow().submitted.last(), Some(NotesEdit::General { build: Some(text), .. }) if text == "Build B")
    );
    rig.settle(Ok(()));
    assert!(!rig.html().contains("id=\"note-build\""));
}

#[test]
fn a_switch_and_return_cannot_reassign_an_outstanding_write() {
    let mut rig = Rig::new();
    assert!(rig.html().contains("Stored A build"));
    rig.open_general();
    rig.type_text("note-strategy", "Ahri strategy");
    rig.click("note-save");
    rig.click("note-save");
    rig.set_champion(86);
    assert!(rig.html().contains("id=\"note-new\""));
    assert!(!rig.html().contains("id=\"note-build\""));
    rig.open_general();
    rig.type_text("note-build", "Garen build");
    rig.click("note-save");
    assert_eq!(
        rig.writes.borrow().submitted.len(),
        1,
        "one notebook document"
    );
    rig.set_champion(103);
    assert!(rig.html().contains("id=\"note-edit\""));
    rig.open_general();
    rig.settle(Ok(()));
    assert!(rig.html().contains("Ahri strategy"));
    rig.set_champion(86);
    rig.open_general();
    assert!(rig.html().contains("Garen build"));
    rig.click("note-save");
    assert!(
        matches!(rig.writes.borrow().submitted.last(), Some(NotesEdit::General { champion_id: 86, build: Some(text), .. }) if text == "Garen build")
    );
    rig.settle(Ok(()));
    assert!(rig.html().contains("id=\"note-new\""));
}

#[test]
fn a_matchup_draft_survives_switches_and_only_its_own_ack_closes_it() {
    let mut rig = Rig::new();
    rig.click("note-matchup-new");
    rig.dispatch("change", "note-enemy-select", Box::new(Input("86".into())));
    assert!(rig.html().contains("id=\"note-matchup-text\""));
    rig.type_text("note-matchup-text", "Matchup A");
    rig.click("note-matchup-save");
    rig.type_text("note-matchup-text", "Matchup B");
    rig.settle(Ok(()));
    assert!(rig.html().contains("Matchup B"));
    rig.set_champion(86);
    assert!(rig.html().contains("id=\"note-matchup-new\""));
    assert!(!rig.html().contains("id=\"note-matchup-text\""));
    rig.set_champion(103);
    assert!(rig.html().contains("Matchup B"));
    rig.click("note-matchup-save");
    rig.settle(Ok(()));
    assert!(!rig.html().contains("id=\"note-matchup-text\""));
}

#[test]
fn rejection_leaves_the_draft_beside_the_stored_text_for_retry() {
    let mut rig = Rig::new();
    rig.open_general();
    rig.type_text("note-build", "Unsaved");
    rig.click("note-save");
    rig.settle(Err(NoteError::WriteFailed));
    let html = rig.html();
    assert!(
        html.contains("id=\"note-build\"") && html.contains("Unsaved"),
        "{html}"
    );
    assert!(html.contains("Stored A build"), "{html}");
    assert!(html.contains("could not be saved"), "{html}");
    rig.click("note-save");
    rig.settle(Ok(()));
    assert!(!rig.html().contains("could not be saved"));
}
