//! A headless page for the component tests: it renders into a `VirtualDom`,
//! fires the events a browser would (an image that fails or loads, a click) and
//! lets the timers the components started run. The document has no renderer here, so an
//! `eval` answers with an error at once and a `setTimeout` pause ends as soon
//! as the page settles.

use std::any::Any;
use std::rc::Rc;

use dioxus::dioxus_core::{ElementId, Event, Mutation};
use dioxus::html::geometry::{ClientPoint, ElementPoint, PagePoint, ScreenPoint};
use dioxus::html::input_data::{MouseButton, MouseButtonSet};
use dioxus::html::{
    HasImageData, HasMouseData, HtmlEventConverter, ImageData, InteractionElementOffset,
    InteractionLocation, Modifiers, ModifiersInteraction, MouseData, PlatformEventData,
    PointerInteraction,
};
use dioxus::prelude::*;

/// Polls a future whose awaits all resolve within a few polls (the fakes
/// never wait for a waker, so no runtime is needed) until it completes. A
/// future still pending after the budget fails the test instead of spinning
/// the test binary until the job times out.
pub(crate) fn wait_immediate<F: std::future::Future>(future: F) -> F::Output {
    const POLL_BUDGET: u32 = 10_000;
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    let mut future = std::pin::pin!(future);
    for _ in 0..POLL_BUDGET {
        if let std::task::Poll::Ready(output) = future.as_mut().poll(&mut cx) {
            return output;
        }
    }
    panic!("the future did not complete within {POLL_BUDGET} polls");
}

/// What the page fires: an image event. Load and error travel as the event
/// name; no component reads `load_error`, so it stays `false`, as it always
/// was when the page fired these events.
struct ImageOutcome;

impl HasImageData for ImageOutcome {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn load_error(&self) -> bool {
        false
    }
}

/// A primary-button click at the origin: the handlers of the components read
/// no coordinates.
struct Click;

impl InteractionLocation for Click {
    fn client_coordinates(&self) -> ClientPoint {
        ClientPoint::zero()
    }

    fn screen_coordinates(&self) -> ScreenPoint {
        ScreenPoint::zero()
    }

    fn page_coordinates(&self) -> PagePoint {
        PagePoint::zero()
    }
}

impl InteractionElementOffset for Click {
    fn element_coordinates(&self) -> ElementPoint {
        ElementPoint::zero()
    }
}

impl ModifiersInteraction for Click {
    fn modifiers(&self) -> Modifiers {
        Modifiers::empty()
    }
}

impl PointerInteraction for Click {
    fn trigger_button(&self) -> Option<MouseButton> {
        Some(MouseButton::Primary)
    }

    fn held_buttons(&self) -> MouseButtonSet {
        MouseButtonSet::empty()
    }
}

impl HasMouseData for Click {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

macro_rules! never_fired {
    ($($method:ident -> $data:ident),* $(,)?) => {
        $(
            fn $method(&self, _: &PlatformEventData) -> dioxus::html::$data {
                unreachable!("the page fires image events only")
            }
        )*
    };
}

/// The converter the renderers register; the web view and the browser do it in
/// production, the page does it for the one event type it fires.
struct ImageEvents;

impl HtmlEventConverter for ImageEvents {
    fn convert_image_data(&self, event: &PlatformEventData) -> ImageData {
        let outcome = event
            .downcast::<ImageOutcome>()
            .expect("the page fires `ImageOutcome`");
        let _ = outcome;
        ImageData::new(ImageOutcome)
    }

    fn convert_mouse_data(&self, _: &PlatformEventData) -> MouseData {
        MouseData::new(Click)
    }

    never_fired! {
        convert_animation_data -> AnimationData,
        convert_cancel_data -> CancelData,
        convert_clipboard_data -> ClipboardData,
        convert_composition_data -> CompositionData,
        convert_drag_data -> DragData,
        convert_focus_data -> FocusData,
        convert_form_data -> FormData,
        convert_keyboard_data -> KeyboardData,
        convert_media_data -> MediaData,
        convert_mounted_data -> MountedData,
        convert_pointer_data -> PointerData,
        convert_resize_data -> ResizeData,
        convert_scroll_data -> ScrollData,
        convert_selection_data -> SelectionData,
        convert_toggle_data -> ToggleData,
        convert_touch_data -> TouchData,
        convert_transition_data -> TransitionData,
        convert_visible_data -> VisibleData,
        convert_wheel_data -> WheelData,
    }
}

pub struct Page {
    dom: VirtualDom,
    listeners: Vec<(String, ElementId)>,
    /// How many listeners each batch of mutations created, oldest first.
    batches: Vec<usize>,
}

impl Page {
    pub fn new<F: Fn() -> Element + Clone + 'static>(component: F) -> Self {
        dioxus::html::set_event_converter(Box::new(ImageEvents));
        let mut dom = VirtualDom::new_with_props(move |_| component(), ());
        let mutations = dom.rebuild_to_vec();
        let mut page = Self {
            dom,
            listeners: Vec::new(),
            batches: Vec::new(),
        };
        page.remember_listeners(mutations.edits);
        page
    }

    fn remember_listeners(&mut self, edits: Vec<Mutation>) {
        let before = self.listeners.len();
        for edit in edits {
            if let Mutation::NewEventListener { name, id } = edit {
                self.listeners.push((name, id));
            }
        }
        if self.listeners.len() > before {
            self.batches.push(self.listeners.len() - before);
        }
    }

    pub fn html(&self) -> String {
        dioxus_ssr::render(&self.dom)
    }

    /// Runs what changed since the last call, timers included.
    pub fn settle(&mut self) {
        let mutations = self.dom.render_immediate_to_vec();
        self.remember_listeners(mutations.edits);
    }

    /// How many listeners of that name the page has created so far. An element
    /// that is built again creates its listeners again, so the count moves by a
    /// remount and by nothing else.
    pub fn listener_count(&self, name: &str) -> usize {
        self.listeners
            .iter()
            .filter(|(listener, _)| listener == name)
            .count()
    }

    /// Lets the effects and the tasks of the page run, as the event loop of a
    /// renderer would between two renders, and renders what they changed.
    pub fn run_effects(&mut self) {
        for _ in 0..4 {
            self.dom.process_events();
            self.settle();
        }
    }

    /// Changes a signal of the page from outside, as a parent would.
    pub fn update(&mut self, change: impl FnOnce()) {
        self.update_with(change);
    }

    /// Like [`Page::update`], handing back what the change returned.
    pub fn update_with<R>(&mut self, change: impl FnOnce() -> R) -> R {
        let result = self.dom.in_runtime(change);
        self.settle();
        result
    }

    /// Like [`Page::update`] from inside the app's scope, where a change may
    /// spawn a task (a fetch, an eval).
    pub fn update_in_app<R>(&mut self, change: impl FnOnce() -> R) -> R {
        let result = self.dom.in_scope(ScopeId::APP, change);
        self.settle();
        result
    }

    /// The `nth` listener of `name`, in the order the elements were created.
    fn listener_id(&self, name: &str, nth: usize) -> ElementId {
        self.listeners
            .iter()
            .filter(|(listener, _)| listener == name)
            .map(|(_, id)| *id)
            .nth(nth)
            .unwrap_or_else(|| panic!("no `{name}` listener number {nth}"))
    }

    /// Fires one image event on `id` and settles, as the browser would.
    fn fire_image_at(&mut self, name: &str, id: ElementId) {
        let event: Rc<dyn Any> = Rc::new(PlatformEventData::new(Box::new(ImageOutcome)));
        self.dom
            .runtime()
            .handle_event(name, Event::new(event, false), id);
        self.settle();
    }

    /// The `nth` image event of that name, in the order the elements were
    /// created. `error` is a failed load, `load` a finished one.
    pub fn fire_image(&mut self, name: &str, nth: usize) {
        let id = self.listener_id(name, nth);
        self.fire_image_at(name, id);
    }

    /// Fires every listener of that name among the newest batch that created
    /// one: what the last render built, whatever older elements were before.
    pub fn fire_latest_images(&mut self, name: &str) {
        let mut end = self.listeners.len();
        let mut found = Vec::new();
        for size in self.batches.iter().rev() {
            let batch = &self.listeners[end - size..end];
            found = batch
                .iter()
                .filter(|(listener, _)| listener == name)
                .map(|(_, id)| *id)
                .collect();
            if !found.is_empty() {
                break;
            }
            end -= size;
        }
        assert!(!found.is_empty(), "no `{name}` listener in a batch");
        for id in found {
            self.fire_image_at(name, id);
        }
    }

    /// The `nth` `click` listener, in the order the elements were created.
    pub fn click(&mut self, nth: usize) {
        let id = self.listener_id("click", nth);
        let event: Rc<dyn Any> = Rc::new(PlatformEventData::new(Box::new(Click)));
        self.dom
            .runtime()
            .handle_event("click", Event::new(event, true), id);
        self.settle();
    }
}
