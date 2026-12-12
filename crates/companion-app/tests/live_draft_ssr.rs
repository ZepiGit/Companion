//! SSR oracle for the draft board and the champ select part of the topbar.
//! The golden file `companion-core/tests/golden/draft_board.json` holds, after
//! every step of every recorded case, the DOM the old ui/main.js left in
//! `#live-draft` and in the four banner nodes, as canonical lines. Each case
//! is replayed through the session (`draft_board::script`) and the components
//! must render the same tree after every step: the board from the step's view,
//! the topbar from the step's session and the Champs page inputs it read.

#[path = "common/dom_lines.rs"]
mod dom_lines;

#[path = "common/ssr_render.rs"]
mod ssr_render;

use std::sync::LazyLock;

use companion_app::live::DraftBoard;
use companion_app::topbar::Topbar;
use companion_app::AppState;
use companion_core::assets_url::StaticMeta;
use companion_core::draft_board::script::{oracle_assets, run, ScriptStep};
use companion_core::i18n::Lang;
use companion_core::prefs::PrefStore;
use dioxus::prelude::*;
use dom_lines::{compare, golden_cases, lines_of, strings};
use serde_json::Value;
use ssr_render::render;

const GOLDEN: &str = include_str!("../../companion-core/tests/golden/draft_board.json");

/// The 2.6 MB golden's cases, parsed once per test binary.
static CASES: LazyLock<Vec<Value>> = LazyLock::new(|| golden_cases(GOLDEN));

// ---- rendering ------------------------------------------------------------------------------

fn board_html(step: &ScriptStep) -> String {
    let view = step.board.clone();
    let lang = step.lang;
    render(move || {
        rsx! { DraftBoard { view: view.clone(), lang, on_pick: Callback::new(|_| {}) } }
    })
}

/// The topbar over an app state that holds the step's session, the oracle's
/// catalog and the Champs page inputs of the step.
fn topbar_html(step: &ScriptStep) -> String {
    let step = step.clone();
    render(move || {
        let state = use_hook(AppState::new);
        let lang = step.lang;
        {
            let mut prefs = state.prefs();
            let entries: Vec<(&str, &str)> = if lang == Lang::En {
                Vec::new()
            } else {
                vec![("uiLang_v1", lang.code())]
            };
            prefs.set(PrefStore::with_snapshot("main", entries));
            let assets = oracle_assets();
            let mut catalogs = state.data.static_data.state;
            catalogs.write().meta =
                companion_app::data::static_data::CatalogState::Ready(StaticMeta {
                    version: assets.version.clone().unwrap_or_default(),
                    champions: assets.champs.clone().unwrap_or_default(),
                    spells: assets.spells.clone().unwrap_or_default(),
                    ..StaticMeta::default()
                });
            let mut session = state.live.session;
            session.set(step.session.clone());
            let mut rec_pos = state.data.champs.rec_pos;
            rec_pos.set(step.rec_pos.clone());
            let mut page = state.data.champs.detail.page;
            page.write().last_syn = step.browse_synergies.clone();
            page.write().last_rec = step.browse_recommendation.clone();
        }
        use_context_provider(|| state.clone());
        rsx! { Topbar {} }
    })
}

#[test]
fn the_board_renders_the_dom_of_the_old_page_after_every_step() {
    let assets = oracle_assets();
    assert!(CASES.len() >= 45);
    for case in CASES.iter() {
        let id = case["id"].as_str().expect("an id");
        let steps = run(&case["args"][0], &assets);
        let recorded = case["result"].as_array().expect("steps");
        // A zip would silently compare a prefix if the replay and the golden
        // disagreed on the step count.
        assert_eq!(
            steps.len(),
            recorded.len(),
            "{id}: replayed vs recorded steps"
        );
        for (step, record) in steps.iter().zip(recorded) {
            let label = record["step"].as_str().expect("a label");
            let actual = lines_of(&board_html(step), &["live-draft"]);
            compare(id, label, "board", &actual, &strings(&record["board"]));
        }
    }
}

#[test]
fn the_topbar_renders_the_banner_of_the_old_page_after_every_step() {
    let assets = oracle_assets();
    for case in CASES.iter() {
        let id = case["id"].as_str().expect("an id");
        let steps = run(&case["args"][0], &assets);
        let recorded = case["result"].as_array().expect("steps");
        // A zip would silently compare a prefix if the replay and the golden
        // disagreed on the step count.
        assert_eq!(
            steps.len(),
            recorded.len(),
            "{id}: replayed vs recorded steps"
        );
        for (step, record) in steps.iter().zip(recorded) {
            let label = record["step"].as_str().expect("a label");
            let actual = lines_of(
                &topbar_html(step),
                &["champ", "champ-vs", "banner-matchup", "phase"],
            );
            compare(id, label, "banner", &actual, &strings(&record["banner"]));
        }
    }
}

/// Every `data-i18n` label of the board speaks the language of the page.
#[test]
fn every_label_of_the_board_is_translated_in_every_language() {
    let assets = oracle_assets();
    for (id, at_least) in [("draft-active-full-analysis", 14), ("prepick-advisor", 5)] {
        let case = CASES
            .iter()
            .find(|case| case["id"] == id)
            .expect("the case");
        let steps = run(&case["args"][0], &assets);
        let mut step = steps.last().expect("a step").clone();
        for lang in [Lang::En, Lang::De, Lang::Es, Lang::Ko, Lang::Fr] {
            step.lang = lang;
            step.board.labels = companion_core::draft_board::view::BoardLabels::new(lang);
            let html = board_html(&step);
            let tree = dom_lines::parse(&html);
            let mut checked = 0;
            fn walk(node: &dom_lines::Node, lang: Lang, checked: &mut usize) {
                if let dom_lines::Node::Element {
                    attrs, children, ..
                } = node
                {
                    if let Some((_, key)) = attrs.iter().find(|(name, _)| name == "data-i18n") {
                        let text: String = children
                            .iter()
                            .filter_map(|child| match child {
                                dom_lines::Node::Text(text) => Some(text.as_str()),
                                dom_lines::Node::Element { .. } => None,
                            })
                            .collect();
                        assert_eq!(
                            text,
                            companion_core::i18n::t(key, lang),
                            "{key} in {lang:?}"
                        );
                        *checked += 1;
                    }
                    for child in children {
                        walk(child, lang, checked);
                    }
                }
            }
            for node in &tree {
                walk(node, lang, &mut checked);
            }
            assert!(
                checked >= at_least,
                "{id}: the labels were found ({checked})"
            );
        }
    }
}
