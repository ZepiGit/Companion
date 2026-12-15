//! The quick pick of the builds tab asks for the lane the champions tab has
//! chosen (`browseDataContext` reads `recPos`), not for a lane of its own.

use std::cell::RefCell;
use std::rc::Rc;

use dioxus::prelude::*;

use super::{seed_test_catalogs, use_builds_ctx_with_clock};
use crate::dom_tests::Page;
use crate::state::AppState;

const VERSION: &str = "16.18.1";

/// A page that mounts the builds state with Diana picked and the catalogs
/// loaded, and writes the quick pick's request into the markup. The state
/// handle comes out through `holder` so a test can move the champions tab.
fn probe(holder: Rc<RefCell<Option<AppState>>>, routed: bool) -> Page {
    Page::new(move || {
        let state = use_hook(AppState::new);
        if routed {
            use_context_provider(|| companion_core::shell::TabId::Builds);
        }
        use_context_provider(|| state.clone());
        use_hook({
            let state = state.clone();
            let holder = holder.clone();
            move || {
                seed_test_catalogs(&state, VERSION);
                *holder.borrow_mut() = Some(state);
            }
        });
        let ctx = use_builds_ctx_with_clock(&state, Rc::new(|| 0));
        let request = ctx.quick_request.read().clone();
        let text = match request {
            Some(request) => format!(
                "position={} role={}",
                request.context.position,
                request.context.role.as_deref().unwrap_or("none")
            ),
            None => "no request".to_owned(),
        };
        rsx! { p { id: "quick-request", "{text}" } }
    })
}

fn request_text(page: &Page) -> String {
    let html = page.html();
    let start = html.find(r#"id="quick-request">"#).expect("the probe") + 19;
    let end = html[start..].find("</p>").expect("the probe end") + start;
    html[start..end].to_owned()
}

#[test]
fn a_dormant_builds_panel_waits_for_activation_and_resumes_with_the_current_lane() {
    use companion_core::shell::TabId;
    let holder = Rc::new(RefCell::new(None));
    let mut page = probe(holder.clone(), true);
    page.settle();
    let mut state = holder.borrow().clone().expect("mounted");
    assert_eq!(request_text(&page), "no request");
    page.update(|| state.active_tab.set(TabId::Builds));
    assert_eq!(request_text(&page), "position=AUTO role=none");
    page.update(|| state.active_tab.set(TabId::Live));
    page.update(|| state.data.champs.rec_pos.set("BOTTOM".into()));
    assert_eq!(request_text(&page), "no request");
    page.update(|| state.active_tab.set(TabId::Builds));
    assert_eq!(request_text(&page), "position=BOTTOM role=ADC");
}

#[test]
fn the_quick_pick_asks_for_the_lane_the_champions_tab_chose() {
    let holder = Rc::new(RefCell::new(None));
    let mut page = probe(holder.clone(), false);
    page.settle();
    assert_eq!(
        request_text(&page),
        "position=AUTO role=none",
        "the champions tab starts on the automatic lane"
    );

    for (chosen, position, role) in [
        ("MID", "MID", "MID"),
        ("JUNGLE", "JUNGLE", "JUNGLE"),
        ("BOTTOM", "BOTTOM", "ADC"),
    ] {
        page.update(|| {
            let state = holder.borrow().clone().expect("the page mounted");
            let mut rec_pos = state.data.champs.rec_pos;
            rec_pos.set(chosen.to_owned());
        });
        assert_eq!(
            request_text(&page),
            format!("position={position} role={role}"),
            "the lane {chosen} of the champions tab reaches the request"
        );
    }

    page.update(|| {
        let state = holder.borrow().clone().expect("the page mounted");
        let mut rec_pos = state.data.champs.rec_pos;
        rec_pos.set("AUTO".to_owned());
    });
    assert_eq!(request_text(&page), "position=AUTO role=none");
}
