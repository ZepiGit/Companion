//! The toast hull (Ticket 46): `#dashboard-toast` of ui/index.html sits outside
//! the app shell and announces transient messages via role=status. The shell
//! renders the hull; filling it follows with the tab tickets.

use dioxus::prelude::*;

#[component]
pub fn Toast() -> Element {
    rsx! {
        div { id: "dashboard-toast", class: "dashboard-toast", role: "status", "aria-live": "polite", hidden: true }
    }
}
