//! SSR oracle for the live board, the no-game hint, the customize drawer, the
//! toast and the customize button. The golden file
//! `companion-core/tests/golden/live_board.json` holds, after every step of
//! every recorded case, the DOM the old ui/main.js left in `#live-rec` (with
//! its hidden compatibility hosts), `#live-empty`, `#customize-drawer`,
//! `#dashboard-toast` and `#customize-btn`, as canonical lines. Each case is
//! replayed through the board (`live_board::script`) and the components must
//! render the same trees after every step, mounted with the step's order.

#[path = "common/dom_lines.rs"]
mod dom_lines;

use companion_app::live::board::{BoardView, LiveEmpty};
use companion_app::live::customize::{CustomizeButton, DrawerView};
use companion_app::toast::ToastView;
use companion_core::live_board::script::{oracle_catalog, run, ScriptStep};
use dioxus::prelude::*;
use dom_lines::{compare, lines_of, strings};
use serde_json::Value;

fn golden() -> Vec<Value> {
    let text = include_str!("../../companion-core/tests/golden/live_board.json");
    let file: Value = serde_json::from_str(text).expect("the golden parses");
    file["cases"].as_array().expect("cases").clone()
}

fn render<F: Fn() -> Element + Clone + 'static>(component: F) -> String {
    let mut dom = VirtualDom::new_with_props(move |_| component(), ());
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

fn board_html(step: &ScriptStep) -> String {
    let board = step.board.clone();
    let lang = step.lang;
    render(move || {
        let board = board.clone();
        rsx! {
            BoardView {
                dashboard: board.dashboard.clone(),
                panel: board.panel.clone(),
                matchups: board.matchups.clone(),
                next: board.next.clone(),
                mayhem: board.mayhem.clone(),
                hosts: board.hosts.clone(),
                lang,
                left: board.dashboard.left.clone(),
                right: board.dashboard.right.clone(),
                mayhem_first: board.dashboard.mayhem_first,
                on_action: EventHandler::new(|_| {}),
            }
        }
    })
}

fn shell_html(step: &ScriptStep) -> String {
    let board = step.board.clone();
    let lang = step.lang;
    let tab = step.tab.clone();
    render(move || {
        let board = board.clone();
        let dashboard = board.dashboard.clone();
        rsx! {
            LiveEmpty { hidden: board.empty_hidden, lang, on_action: EventHandler::new(|_| {}) }
            DrawerView { dashboard: dashboard.clone(), lang, on_close: Callback::new(|_| {}), on_action: EventHandler::new(|_| {}) }
            ToastView { toast: dashboard.toast.clone(), lang, on_undo: Callback::new(|_| {}) }
            CustomizeButton {
                key_name: dashboard.button_key,
                pressed: dashboard.button_pressed,
                hidden: tab != "live",
                lang,
                on_click: Callback::new(|_| {}),
            }
        }
    })
}

#[test]
fn the_live_board_renders_the_dom_of_the_old_page_after_every_step() {
    let cases = golden();
    let catalog = &cases
        .iter()
        .find(|case| case["id"] == "catalog")
        .expect("the catalog case")["result"];
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../crates/companion-core/tests/fixtures/items-preview-16.18.1.json"
    ))
    .expect("the item fixture parses");
    let (assets, db) = oracle_catalog(catalog, &fixture);
    let mut steps_checked = 0;
    for case in cases.iter().filter(|case| case["id"] != "catalog") {
        let id = case["id"].as_str().expect("an id");
        let steps = run(&case["args"][0], &assets, &db);
        let recorded = case["result"].as_array().expect("steps");
        for (step, record) in steps.iter().zip(recorded) {
            let label = record["step"].as_str().expect("a label");
            let html = board_html(step);
            compare(
                id,
                label,
                "board",
                &lines_of(&html, &["live-rec"]),
                &strings(&record["board"]),
            );
            compare(
                id,
                label,
                "compat",
                &lines_of(
                    &html,
                    &[
                        "live-rec-meta",
                        "live-source",
                        "live-items",
                        "live-act-save",
                    ],
                ),
                &strings(&record["compat"]),
            );
            let shell = shell_html(step);
            compare(
                id,
                label,
                "empty",
                &lines_of(&shell, &["live-empty"]),
                &strings(&record["empty"]),
            );
            compare(
                id,
                label,
                "drawer",
                &lines_of(&shell, &["customize-drawer"]),
                &strings(&record["drawer"]),
            );
            compare(
                id,
                label,
                "toast",
                &lines_of(&shell, &["dashboard-toast"]),
                &strings(&record["toast"]),
            );
            compare(
                id,
                label,
                "button",
                &lines_of(&shell, &["customize-btn"]),
                &strings(&record["button"]),
            );
            steps_checked += 1;
        }
    }
    assert!(
        steps_checked > 150,
        "the golden file has its steps ({steps_checked})"
    );
}
