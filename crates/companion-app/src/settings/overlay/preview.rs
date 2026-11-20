//! The settings preview of the overlay: the inline preview in the item card
//! and the hotkey diagram with its target chain. The model is
//! `companion_core::overlay_cards::preview`; this module feeds it what the
//! page knows (item table, carried items, gold, match and builds contexts)
//! and paints what it drew.
//!
//! The old page called `updateGoldTarget` whenever a live snapshot, the
//! builds, the item table or the champion changed. [`use_preview_page`] is
//! that call: an effect over a memo of exactly those inputs, so unrelated
//! changes (a language switch, an opacity write) neither run it nor end a
//! preview-only target.

use companion_core::i18n::Lang;
use companion_core::items::ItemContext;
use companion_core::overlay_cards::preview::Page;
use companion_core::prefs::keys as K;
use dioxus::prelude::*;

use crate::builds::{item_context_of, item_version, use_item_db, Shared};
use crate::image::FallbackImg;
use crate::settings::text;
use crate::state::AppState;

use super::{read_overlay, runtime, use_host};

/// Everything the gold-target pass reads. The memo of it wakes the effect
/// only when one of them really changed.
#[derive(Clone, PartialEq)]
struct Inputs {
    db: Option<Shared<companion_core::items::ItemDb>>,
    owned: Vec<i64>,
    gold: f64,
    /// The live snapshot of a running game that asked for this pass: equal
    /// inputs still replace a preview-only target.
    live_renders: u64,
    match_context: Option<ItemContext>,
    live_champion: Option<String>,
    mode: companion_core::shell::Mode,
    champion_id: Option<i64>,
    /// The stored values the build and the target are read from.
    stored: [Option<String>; 5],
    bound: bool,
}

/// What the page knows, from the inputs.
fn page_of(inputs: &Inputs) -> Page {
    let db = inputs.db.as_ref().map(|db| db.0.clone());
    let version = item_version(db.as_deref());
    Page {
        match_context: inputs.match_context.clone().map(|mut context| {
            context.asset_version = version.clone();
            context
        }),
        builds_context: item_context_of(inputs.mode, version, inputs.champion_id),
        db,
        owned: inputs.owned.clone(),
        gold: inputs.gold,
        champion_id: inputs.champion_id,
        live_champion: inputs.live_champion.clone(),
    }
}

/// Keeps the preview in step with the page: runs the gold-target pass of the
/// old page whenever one of its inputs changes.
pub fn use_preview_page(state: &AppState) {
    let db = use_item_db(state);
    let reader = state.clone();
    let inputs = use_memo(move || {
        let facts = reader.overlay.facts();
        let prefs = reader.prefs();
        let store = prefs.read();
        let stored = [
            K::BUILDS_V2,
            K::CURRENT_CHAMP,
            K::SKIPS_V1,
            K::FLEX_TARGET_V1,
            K::TARGET_MODE_V1,
        ]
        .map(|key| store.get(key).map(str::to_owned));
        Inputs {
            db: db.read().clone(),
            owned: reader.owned_items(),
            gold: facts.gold,
            live_renders: facts.live_renders,
            match_context: facts.match_context,
            live_champion: facts.live_champion,
            mode: reader.mode(),
            champion_id: reader
                .data
                .champion
                .current
                .read()
                .as_ref()
                .map(|pick| pick.id),
            stored,
            bound: reader.overlay.is_bound(),
        }
    });
    let state = state.clone();
    use_effect(move || {
        let inputs = inputs();
        if !inputs.bound {
            return;
        }
        let page = page_of(&inputs);
        let gold = page.gold;
        let prefs = state.prefs();
        let store = prefs.peek();
        state.overlay.modify(|model| {
            model.set_preview_page(page);
            model.gold_target(gold, &store);
        });
    });
}

/// `#overlay-inline-preview`: empty until the cards are bound, then the
/// build target the old page would show, or a sample.
#[component]
pub fn InlinePreview(lang: Lang, bound: bool) -> Element {
    let state = use_context::<AppState>();
    if !bound {
        return rsx! { div { class: "ov-inline-preview", id: "overlay-inline-preview" } };
    }
    let (painted, preview_target) = read_overlay(&state, |model, _, _| {
        (
            model.preview.frame().paint(lang),
            model.preview.dataset_target().map(|id| id.to_string()),
        )
    });
    rsx! {
        div {
            class: "ov-inline-preview",
            id: "overlay-inline-preview",
            "data-preview-target": preview_target,
            style: "background-color: {painted.background};",
            div { class: "live-buy-target",
                if let Some(icon) = painted.icon.clone() {
                    FallbackImg { class: "live-buy-icon".to_owned(), title: painted.name.clone(), primary: Some(icon) }
                }
                div { class: "live-buy-main",
                    div { class: "live-buy-name-row",
                        span { class: "ov-prev-name", "{painted.name}" }
                        if let Some(total) = painted.total.clone() {
                            span { class: "ov-prev-total", "{total}" }
                        }
                    }
                    div { class: "live-gold-track",
                        span { style: "transform: {painted.scale};" }
                    }
                }
            }
            if !painted.components.is_empty() {
                div { class: "live-component-row",
                    for (index, component) in painted.components.iter().enumerate() {
                        // A recipe can list one component twice (two Needlessly
                        // Large Rods), so the name is no key.
                        div { key: "{index}", class: if component.affordable { "live-component affordable" } else { "live-component" },
                            if let Some(icon) = component.icon.clone() {
                                FallbackImg { class: String::new(), title: component.name.clone(), primary: Some(icon) }
                            }
                            div { class: "component-copy",
                                div { class: "component-head",
                                    span { class: "component-name", "{component.name}" }
                                    span { class: "component-missing", "{component.missing}" }
                                }
                                div {
                                    class: "component-gold-track",
                                    role: "progressbar",
                                    aria_label: "{component.label}",
                                    aria_valuemin: "0",
                                    aria_valuemax: "100",
                                    aria_valuenow: "{component.now}",
                                    span { style: "width: {component.width};" }
                                }
                            }
                        }
                    }
                }
            }
            p { class: "settings-hint ov-prev-note", "{painted.note}" }
        }
    }
}

/// The diagram under the hotkey selects: the two cycle buttons around the
/// chain of open build entries, and the example line.
#[component]
pub fn HotkeyDiagram(lang: Lang, bound: bool) -> Element {
    let state = use_context::<AppState>();
    let host = use_host();
    let (diagram, can_cycle) = read_overlay(&state, |model, _, _| {
        (
            model.preview.diagram().paint(lang),
            model.preview.frame().can_cycle,
        )
    });
    // Before the binding the buttons are as the markup has them; afterwards
    // they follow whether the build has an open target to cycle through.
    let disabled = bound && !can_cycle;
    let previous_host = host.clone();
    let next_host = host;
    rsx! {
        div { class: "hotkey-diagram",
            button {
                r#type: "button",
                class: "hk-chip",
                id: "hk-cycle-prev",
                "data-i18n": "settings.overlay.diagram.previous",
                disabled,
                onclick: move |_| runtime::cycle_preview(&previous_host, -1),
                {text(lang, "settings.overlay.diagram.previous").into_owned()}
            }
            span {
                class: "hk-chain",
                "data-i18n": diagram.chain_default.then_some("settings.overlay.diagram.chain"),
                if diagram.chain_default {
                    {text(lang, "settings.overlay.diagram.chain").into_owned()}
                } else {
                    for (index, chip) in diagram.chips.iter().enumerate() {
                        span { key: "{index}", class: if chip.on { "hk-chain-item on" } else { "hk-chain-item" },
                            if let Some(icon) = chip.icon.clone() {
                                FallbackImg { class: "hk-chain-icon".to_owned(), title: chip.name.clone(), primary: Some(icon) }
                            }
                            span { class: "hk-chain-name", "{chip.name}" }
                        }
                    }
                }
            }
            button {
                r#type: "button",
                class: "hk-chip",
                id: "hk-cycle-next",
                "data-i18n": "settings.overlay.diagram.next",
                disabled,
                onclick: move |_| runtime::cycle_preview(&next_host, 1),
                {text(lang, "settings.overlay.diagram.next").into_owned()}
            }
        }
        p {
            class: "settings-hint hk-example",
            "data-i18n": diagram.example_default.then_some("settings.overlay.diagram.example"),
            "{diagram.example}"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use companion_core::items::{ItemDb, ItemMode};
    use companion_core::shell::Mode;
    use std::rc::Rc;

    fn inputs() -> Inputs {
        Inputs {
            db: None,
            owned: vec![1036],
            gold: 500.0,
            live_renders: 0,
            match_context: None,
            live_champion: None,
            mode: Mode::Aram,
            champion_id: Some(103),
            stored: [None, None, None, None, None],
            bound: true,
        }
    }

    #[test]
    fn the_builds_context_follows_the_mode_and_the_pick() {
        let page = page_of(&inputs());
        assert_eq!(page.builds_context.mode, ItemMode::Aram);
        assert_eq!(page.builds_context.champion_id, Some(103));
        assert_eq!(page.champion_id, Some(103));
        assert_eq!((page.owned, page.gold), (vec![1036], 500.0));
        assert!(page.match_context.is_none());
    }

    #[test]
    fn the_contexts_are_pinned_to_the_patch_of_the_table_in_use() {
        // `assetVersion: LolData.itemVersion || LolData.version`
        // (ui/main.js:1411, 1424), whatever rows the table holds.
        let db = ItemDb::default().with_versions(None, Some("16.18.1".to_owned()));
        let mut with_match = inputs();
        with_match.db = Some(Shared(Rc::new(db)));
        with_match.match_context = Some(ItemContext::default());
        let page = page_of(&with_match);
        assert_eq!(
            page.builds_context.asset_version.as_deref(),
            Some("16.18.1")
        );
        assert_eq!(
            page.match_context.expect("kept").asset_version.as_deref(),
            Some("16.18.1")
        );
        // A table that names no patch at all pins nothing.
        let mut unnamed = inputs();
        unnamed.db = Some(Shared(Rc::new(ItemDb::default())));
        unnamed.match_context = Some(ItemContext::default());
        let page = page_of(&unnamed);
        assert_eq!(page.builds_context.asset_version, None);
        assert_eq!(page.match_context.expect("kept").asset_version, None);
    }
}
