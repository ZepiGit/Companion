//! Runtime oracle for the notebook editor's prop reactivity (N1): the
//! champion, `save_pending` and `save_error` props are plain values, so the
//! switch and save-close effects must follow them through `use_reactive!` —
//! a `use_memo` over a prop never recomputes and leaves the editor locked
//! on the first champion. This host drives the real editor in a
//! `VirtualDom`, flips its props through signals and clicks its buttons the
//! way a renderer dispatches them.

#[path = "common/event_fakes.rs"]
mod event_fakes;

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

use companion_app::champs::detail::notes::{ChampionNotesEditor, NotesEdit};
use companion_core::i18n::Lang;
use companion_core::notes::{ChampionNote, ChampionNotesDocument, NoteError};
use dioxus::core::{ElementId, Mutation};
use dioxus::html::MouseData;
use dioxus::prelude::*;
use event_fakes::TestMouse;

macro_rules! body {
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

fn catalog() -> Vec<(i64, String)> {
    vec![
        (86, "Garen".to_owned()),
        (103, "Ahri".to_owned()),
        (157, "Yasuo".to_owned()),
    ]
}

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

/// The host signals the test flips: the champion in view, the in-flight
/// flag and the last write error, exactly the editor's props.
#[derive(Clone, Copy)]
struct HostSignals {
    champion: Signal<i64>,
    pending: Signal<bool>,
    error: Signal<Option<NoteError>>,
}

/// A mounted editor plus the wiring to flip its props and click until a
/// view marker shows (see `click_until`).
struct Rig {
    dom: VirtualDom,
    signals: Rc<RefCell<Option<HostSignals>>>,
    /// Live click listeners in registration (DOM) order.
    clicks: Vec<ElementId>,
}

impl Rig {
    fn new() -> Self {
        let signals: Rc<RefCell<Option<HostSignals>>> = Rc::new(RefCell::new(None));
        let applied: Rc<RefCell<Vec<NotesEdit>>> = Rc::new(RefCell::new(Vec::new()));
        let host_signals = signals.clone();
        let host_applied = applied.clone();
        let dom = VirtualDom::new_with_props(
            move |_| {
                let champion = use_signal(|| 103);
                let pending = use_signal(|| false);
                let error = use_signal(|| None::<NoteError>);
                *host_signals.borrow_mut() = Some(HostSignals {
                    champion,
                    pending,
                    error,
                });
                let current = champion();
                // Stored note of the champion in view, reread from the host
                // signal on every render, like `NotesSection` does.
                let stored = if current == 103 {
                    Some(ahri_note())
                } else {
                    None
                };
                let edits = host_applied.clone();
                rsx! {
                    ChampionNotesEditor {
                        champion_id: current,
                        stored,
                        malformed: false,
                        enemies: catalog(),
                        lang: Lang::En,
                        save_error: error(),
                        save_pending: pending(),
                        on_apply: Callback::new(move |edit: NotesEdit| {
                            edits.borrow_mut().push(edit);
                        }),
                    }
                }
            },
            (),
        );
        let _ = applied;
        let mut rig = Self {
            dom,
            signals,
            clicks: Vec::new(),
        };
        // The one full mount: `rebuild_to_vec` wipes hook state, so it may
        // only ever run here, before any step. Its batch carries every
        // initial click listener in DOM order.
        for edit in rig.dom.rebuild_to_vec().edits {
            if let Mutation::NewEventListener { name, id } = edit {
                if name == "click" {
                    rig.clicks.push(id);
                }
            }
        }
        rig
    }

    /// Renders one step incrementally (`rebuild_to_vec` would wipe all
    /// hook state, `render_immediate_to_vec` diffs the dirty scopes and
    /// keeps it). Removed branches never emit listener removals, so the
    /// live buttons are tracked per batch: a view change mounts its
    /// buttons in one round, a same-branch prop change keeps the buttons
    /// of the last batch that registered any.
    fn refresh(&mut self) {
        // Several immediate rounds: a reactive effect fires on the round
        // after the render that changed its prop, and sets signals that
        // dirty their scopes for the round after that. Registrations
        // accumulate (removals are never emitted); dead ids are harmless
        // to dispatch — the runtime ignores a listener that is gone.
        for _ in 0..6 {
            for edit in self.dom.render_immediate_to_vec().edits {
                if let Mutation::NewEventListener { name, id } = edit {
                    if name == "click" && !self.clicks.contains(&id) {
                        self.clicks.push(id);
                    }
                }
            }
        }
    }

    fn html(&mut self) -> String {
        self.refresh();
        dioxus_ssr::render(&self.dom)
    }

    fn signals(&self) -> HostSignals {
        *self.signals.borrow().as_ref().expect("the host rendered")
    }

    /// Clicks buttons newest-first until the view shows `marker`.
    /// Static html ids never reach the mutations (they ride the rsx
    /// templates), so no registration can be named — but a wrong click is
    /// recoverable here: the host re-derives the stored note on every
    /// render, and a wrongly opened form closes through the pending fall
    /// below. Dead registrations are skipped by the runtime.
    fn click_until(&mut self, marker: &str) {
        let mut tried = std::collections::HashSet::new();
        for _ in 0..32 {
            self.refresh();
            let html = dioxus_ssr::render(&self.dom);
            if html.contains(marker) {
                return;
            }
            let form_open =
                html.contains("id=\"note-build\"") || html.contains("id=\"note-matchup-text\"");
            if form_open && marker != "id=\"note-build\"" && marker != "id=\"note-matchup-text\"" {
                self.pending_fall();
                continue;
            }
            let Some(target) = self
                .clicks
                .iter()
                .rev()
                .find(|id| !tried.contains(*id))
                .copied()
            else {
                panic!("no untried click listener left for {marker}");
            };
            tried.insert(target);
            let event = Event::new(
                Rc::new(PlatformEventData::new(Box::new(TestMouse))) as Rc<dyn Any>,
                true,
            );
            self.dom.runtime().handle_event("click", event, target);
        }
        panic!("{marker} never appeared");
    }

    /// Drives one host write cycle to success: pending rises and falls
    /// with no error, which closes whichever form is open.
    fn pending_fall(&mut self) {
        let mut signals = self.signals();
        signals.error.set(None);
        signals.pending.set(true);
        self.refresh();
        signals.pending.set(false);
        self.refresh();
    }

    fn set_champion(&mut self, champion: i64) {
        let mut signals = self.signals();
        signals.champion.set(champion);
    }
}

#[test]
fn champion_switches_follow_the_prop_and_a_confirmed_save_closes_the_form() {
    dioxus::html::set_event_converter(Box::new(TestConverter));
    let mut rig = Rig::new();

    // Ahri (103) with a stored note: Edit opens the general form.
    let html = rig.html();
    assert!(html.contains("Stored A build"), "stored view: {html}");
    rig.click_until("id=\"note-build\"");
    let html = rig.html();
    assert!(html.contains("id=\"note-build\""), "form open: {html}");
    assert!(html.contains("Stored A build"), "draft loaded: {html}");

    // Switch to Garen (86, no note): the switch effect must stash-close
    // Ahri's form — Garen shows his empty stored view, not Ahri's form.
    rig.set_champion(86);
    let html = rig.html();
    assert!(
        html.contains("id=\"note-new\""),
        "Garen stored view after the switch: {html}"
    );
    assert!(
        !html.contains("id=\"note-build\""),
        "Ahri's form is closed for Garen: {html}"
    );

    // Back to Ahri: stored view again (form closed by the switch), and
    // Edit reopens the form with the stashed draft.
    rig.set_champion(103);
    let html = rig.html();
    assert!(
        html.contains("id=\"note-edit\""),
        "Ahri stored view: {html}"
    );
    rig.click_until("id=\"note-build\"");
    let html = rig.html();
    assert!(
        html.contains("Stored A build"),
        "the stashed draft is back: {html}"
    );

    // A confirmed write closes the form: pending rises and falls with no
    // error, and the stored view (not the form) shows afterwards.
    let mut signals = rig.signals();
    signals.pending.set(true);
    assert!(
        rig.html().contains("id=\"note-build\""),
        "still open while the write is in flight"
    );
    signals.pending.set(false);
    let html = rig.html();
    assert!(
        !html.contains("id=\"note-build\""),
        "a confirmed save closes the form: {html}"
    );
    assert!(
        html.contains("Stored A build"),
        "stored view after save: {html}"
    );

    // An open matchup form is stashed with its form state and restored on
    // return: closed for Garen, open again for Ahri without a new click.
    rig.click_until("id=\"note-matchup-text\"");
    let html = rig.html();
    assert!(
        html.contains("id=\"note-matchup-text\""),
        "matchup form: {html}"
    );
    rig.set_champion(86);
    let html = rig.html();
    assert!(
        html.contains("id=\"note-matchup-new\"") && !html.contains("id=\"note-matchup-text\""),
        "matchup form stashed away for Garen: {html}"
    );
    rig.set_champion(103);
    let html = rig.html();
    assert!(
        html.contains("id=\"note-matchup-text\""),
        "matchup form restored on return: {html}"
    );

    // The restored matchup form closes the same way on a confirmed write.
    rig.pending_fall();
    let html = rig.html();
    assert!(
        !html.contains("id=\"note-matchup-text\""),
        "a confirmed save closes the matchup form: {html}"
    );

    // A rejected write keeps the form open with the localized error.
    rig.click_until("id=\"note-build\"");
    let mut signals = rig.signals();
    signals.pending.set(true);
    let _ = rig.html();
    signals.error.set(Some(NoteError::WriteFailed));
    signals.pending.set(false);
    let html = rig.html();
    assert!(
        html.contains("id=\"note-build\""),
        "form stays open on failure: {html}"
    );
    assert!(
        html.contains("could not be saved"),
        "localized error: {html}"
    );
}
