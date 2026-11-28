//! Ticket 78, gap 25: the disclosure keeps its focus, and a language switch
//! keeps the search hits and every node of a hidden card. The old
//! overlay-cards spec asserts both against the live DOM: Escape closes the
//! details and hands the focus back to the disclosure button; closing from
//! inside the details hands it back before they hide; a language refresh
//! keeps the same nodes, the hidden cards included, and a hidden card keeps
//! its descriptions and labels.
//!
//! The tree and the texts are read from what `dioxus-ssr` writes; the two
//! focus paths are read from the scripts `document::eval` is handed, the same
//! way the escape oracle of the augment drawer reads its bridge.

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;
use std::task::{Context, Poll};

use companion_app::settings::log::provide_diagnostic_log;
use companion_app::settings::overlay::card::OverlayCard;
use companion_app::settings::overlay::{Disclosures, OverlayPanel};
use companion_app::settings::{text, SettingsSignals};
use companion_app::AppState;
use companion_core::i18n::Lang;
use companion_core::overlay_cards::registry::CARDS;
use companion_core::prefs::PrefStore;
use dioxus::document::{Document, Eval, EvalError, Evaluator};
use dioxus::html::geometry::{ClientPoint, ElementPoint, PagePoint, ScreenPoint};
use dioxus::html::input_data::{MouseButton, MouseButtonSet};
use dioxus::html::{
    Code, HasKeyboardData, HasMouseData, HtmlEventConverter, InteractionElementOffset,
    InteractionLocation, Key, KeyboardData, Location, Modifiers, ModifiersInteraction, MouseData,
    PlatformEventData, PointerInteraction,
};
use dioxus::prelude::*;

#[path = "common/dom_lines.rs"]
mod dom_lines;

// ---- the rendered tree ----------------------------------------------------------------------------

fn render<F: Fn() -> Element + Clone + 'static>(component: F) -> String {
    let mut dom = VirtualDom::new_with_props(move |_| component(), ());
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

/// The page after the search of the settings filtered three cards out: the
/// global section, the item-diff card and the fullscreen card.
fn hidden_flags() -> Vec<bool> {
    let mut hidden = vec![false; CARDS.len() + 2];
    hidden[0] = true;
    hidden[3] = true;
    hidden[CARDS.len() + 1] = true;
    hidden
}

const LANGS: [(&str, Lang); 5] = [
    ("en", Lang::En),
    ("de", Lang::De),
    ("es", Lang::Es),
    ("ko", Lang::Ko),
    ("fr", Lang::Fr),
];

/// The unbound panel in one language, with the search result above: until the
/// binding the structure is all the page shows.
fn panel(code: &'static str) -> String {
    render(move || {
        let state = use_hook(AppState::new);
        {
            let mut prefs = state.prefs();
            prefs.set(PrefStore::with_snapshot("main", vec![("uiLang_v1", code)]));
        }
        use_context_provider(|| state.clone());
        provide_diagnostic_log();
        use_context_provider(SettingsSignals::new);
        rsx! { OverlayPanel { hidden: hidden_flags() } }
    })
}

/// The canonical lines of the whole host: the global section, the eleven cards
/// and the fullscreen card.
fn host_lines(html: &str) -> Vec<String> {
    let mut ids = vec!["overlay-globals".to_owned()];
    ids.extend(CARDS.iter().map(|def| def.root_id()));
    ids.push("overlay-card-fullscreen".to_owned());
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    dom_lines::lines_of(html, &ids)
}

/// The element lines of a tree: the tags with their attributes, without texts.
fn element_lines(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .filter(|line| line.trim_start().starts_with('<'))
        .cloned()
        .collect()
}

#[test]
fn the_language_switch_keeps_the_search_hits_and_a_hidden_card_keeps_its_markup() {
    let hidden = hidden_flags();
    let mut structure: Option<Vec<String>> = None;
    for (code, lang) in LANGS {
        let html = panel(code);
        let lines = host_lines(&html);

        // A refresh replaces texts only: every node with every attribute stays,
        // the hidden ones included, in every language.
        let elements = element_lines(&lines);
        match &structure {
            Some(reference) => assert_eq!(
                &elements, reference,
                "{code}: a language refresh changed the nodes"
            ),
            None => structure = Some(elements),
        }

        for (index, def) in CARDS.iter().enumerate() {
            let id = def.root_id();
            let roots = dom_lines::lines_of(&html, &[id.as_str()]);
            let root = &roots[0];
            let filtered = hidden[index + 1];
            assert_eq!(
                root.contains("data-search-hidden"),
                filtered,
                "{code}: #{id} keeps its search state"
            );
            assert_eq!(
                root.contains(" hidden "),
                filtered,
                "{code}: #{id} keeps its hidden flag"
            );
        }

        // The card the search filtered out still says what it is: its title and
        // description are its label and its described-by target, and its
        // disclosure is wired to the details that start hidden.
        let def = &CARDS[2];
        assert!(hidden[3], "the item-diff card is the hidden one");
        let card = dom_lines::lines_of(&html, &[def.root_id().as_str()]).join("\n");
        for id in [def.title_id(), def.description_id(), def.details_id()] {
            assert!(
                card.contains(&format!("id=\"{id}\"")),
                "{code}: the hidden card lost #{id}"
            );
        }
        assert!(
            card.contains(&format!("aria-labelledby=\"{}\"", def.title_id())),
            "{code}: the hidden card lost its label"
        );
        assert!(
            card.contains(&format!("aria-describedby=\"{}\"", def.described_by())),
            "{code}: the hidden card lost its described-by target"
        );
        let button = dom_lines::lines_of(&html, &[def.customize_id().as_str()])[0].clone();
        assert!(button.starts_with("<button"), "{code}: {button}");
        assert!(
            button.contains("type=\"button\""),
            "{code}: the disclosure button supplies Enter and Space itself"
        );
        assert!(
            button.contains(&format!("aria-controls=\"{}\"", def.details_id())),
            "{code}: the disclosure lost its details"
        );
        assert!(
            button.contains("aria-expanded=\"false\""),
            "{code}: a fresh disclosure starts closed"
        );
        let details = dom_lines::lines_of(&html, &[def.details_id().as_str()])[0].clone();
        assert!(details.contains(" hidden "), "{code}: {details}");

        // The texts of the hidden card follow the language: the refresh reached
        // it, and no raw key stands in for the translation.
        let lines = dom_lines::lines_of(&html, &[def.root_id().as_str()]);
        for wanted in [
            text(lang, def.title_key),
            text(lang, "settings.overlay.cards.customize"),
        ] {
            let quoted = serde_json::to_string(wanted.as_ref()).expect("a string serializes");
            assert!(
                lines.iter().any(|line| line.trim() == quoted),
                "{code}: the hidden card does not say {wanted}"
            );
        }
        assert!(
            !lines
                .iter()
                .any(|line| line.trim() == "\"settings.overlay.cards.customize\""),
            "{code}: the hidden card shows a raw key"
        );
    }
}

// ---- the focus paths ------------------------------------------------------------------------------

/// The one document a test without a renderer gets: it only writes down the
/// scripts it is asked to evaluate.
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

/// The payload this test sends as a keyboard event.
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

/// The payload of the click: no handler of a card reads it.
struct TestMouse;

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

/// `body!` is the one place the converter does real work: the keyboard group
/// reads the test payload, the mouse group reads nothing, every other event
/// group is never delivered here.
macro_rules! body {
    (convert_keyboard_data, $event:ident) => {
        KeyboardData::new(
            $event
                .downcast::<TestKey>()
                .expect("the test sends a TestKey")
                .clone(),
        )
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

/// The renderers install their own `HtmlEventConverter`; this one serves the
/// two payloads the test sends.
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

/// One card of the registry, rendered without a renderer, with its disclosure
/// open; the signal is handed back so a test can read what a handler wrote.
fn card_dom(
    index: usize,
    scripts: Rc<RefCell<Vec<String>>>,
    open: Rc<RefCell<Option<Signal<Vec<bool>>>>>,
) -> VirtualDom {
    VirtualDom::new_with_props(
        move |_| {
            use_context_provider(|| {
                Rc::new(RecordingDocument {
                    scripts: scripts.clone(),
                }) as Rc<dyn Document>
            });
            let state = use_hook(AppState::new);
            use_context_provider(|| state.clone());
            provide_diagnostic_log();
            use_context_provider(SettingsSignals::new);
            let flags = use_signal(|| vec![true; CARDS.len()]);
            use_context_provider(|| Disclosures(flags));
            *open.borrow_mut() = Some(flags);
            rsx! { OverlayCard { index, hidden: false, lang: Lang::En, bound: false } }
        },
        (),
    )
}

/// The elements that listen for one event, by the id the runtime dispatches to.
fn listeners_of(dom: &mut VirtualDom, event: &str) -> Vec<dioxus::core::ElementId> {
    dom.rebuild_to_vec()
        .edits
        .iter()
        .filter_map(|edit| match edit {
            dioxus::core::Mutation::NewEventListener { name, id } if name == event => Some(*id),
            _ => None,
        })
        .collect()
}

fn press_escape() -> Event<dyn Any> {
    Event::new(
        Rc::new(PlatformEventData::new(Box::new(TestKey {
            key: Key::Escape,
            code: Code::Escape,
        }))) as Rc<dyn Any>,
        true,
    )
}

fn press_primary() -> Event<dyn Any> {
    Event::new(
        Rc::new(PlatformEventData::new(Box::new(()))) as Rc<dyn Any>,
        true,
    )
}

#[test]
fn the_disclosure_hands_its_focus_back_on_escape_and_on_its_button() {
    dioxus::html::set_event_converter(Box::new(TestConverter));

    // Escape inside the open details: they close and the focus returns to the
    // button that opened them.
    let scripts = Rc::new(RefCell::new(Vec::new()));
    let open = Rc::new(RefCell::new(None));
    let mut dom = card_dom(0, scripts.clone(), open.clone());
    let keys = listeners_of(&mut dom, "keydown");
    assert_eq!(keys.len(), 1, "the details carry the one keydown listener");
    dom.runtime()
        .handle_event("keydown", press_escape(), keys[0]);
    let flags = (*open.borrow().as_ref().expect("the card rendered").read()).clone();
    assert!(!flags[0], "Escape closes the details");
    assert!(
        scripts.borrow().iter().any(|script| {
            script.contains("overlay-card-items-customize") && script.contains(".focus()")
        }),
        "Escape hands the focus back to the disclosure button: {:?}",
        scripts.borrow()
    );

    // A click on the button while the focus sits inside the details hands it
    // back before the details hide, exactly like the old page: a hidden
    // element cannot keep the focus.
    let scripts = Rc::new(RefCell::new(Vec::new()));
    let open = Rc::new(RefCell::new(None));
    let mut dom = card_dom(5, scripts.clone(), open.clone());
    let clicks = listeners_of(&mut dom, "click");
    assert_eq!(
        clicks.len(),
        1,
        "the card without detail buttons carries only the disclosure click"
    );
    dom.runtime()
        .handle_event("click", press_primary(), clicks[0]);
    let flags = (*open.borrow().as_ref().expect("the card rendered").read()).clone();
    assert!(!flags[5], "the click closes the details");
    let recorded = scripts.borrow();
    let hand_back = recorded
        .iter()
        .find(|script| script.contains("contains(document.activeElement)"))
        .unwrap_or_else(|| panic!("the focus is handed back first: {recorded:?}"));
    assert!(
        hand_back.contains("overlay-card-augments-details"),
        "{hand_back}"
    );
    assert!(
        hand_back.contains("overlay-card-augments-customize"),
        "{hand_back}"
    );
}
