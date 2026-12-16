//! Game-owned alternate-mode surface. It never follows the champion or mode
//! selected on the Champs page. The session owns fetches and their generations;
//! the board owns the recommendation, offers and picks that passed those guards.

mod augments;
mod items;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use companion_core::items::ItemMode;
use companion_core::rec_model::recommendation_mode;
use companion_ipc::payloads::ProMatch;
use dioxus::prelude::*;
use serde_json::json;

use crate::builds::probuilds_card::SkillMatrix;
use crate::champs::detail::fetch_probuilds;
use crate::champs::detail::items::{IconRow, StatPaint};
use crate::i18n_ctx;
use crate::image::FallbackImg;
use crate::state::AppState;

/// Only an active live snapshot may open an alternate game view. In particular
/// a draft's context or a remembered browse selection cannot open this page.
fn mode_of(in_game: bool, mode: Option<ItemMode>) -> Option<(&'static str, &'static str)> {
    if !in_game {
        return None;
    }
    match mode? {
        ItemMode::Aram => Some(("aram", "queue.aram")),
        ItemMode::Mayhem => Some(("mayhem", "queue.mayhem")),
        ItemMode::Arena => Some(("arena", "queue.arena")),
        ItemMode::Rift | ItemMode::Unknown => None,
    }
}

fn mode_name(mode: ItemMode) -> &'static str {
    match mode {
        ItemMode::Aram => "ARAM",
        ItemMode::Mayhem => "MAYHEM",
        ItemMode::Arena => "ARENA",
        ItemMode::Rift => "RIFT",
        ItemMode::Unknown => "UNKNOWN",
    }
}

fn panel_matches(
    panel: &companion_core::live_board::PanelView,
    mode: ItemMode,
    champion: i64,
) -> bool {
    panel.champion == Some(champion)
        && panel.rec.as_ref().is_some_and(|rec| {
            recommendation_mode(rec) == mode_name(mode)
                && rec
                    .get("championId")
                    .and_then(serde_json::Value::as_i64)
                    .is_none_or(|id| id == champion)
        })
}

/// Whether the board's alternate-mode cards own this panel for the active game.
/// Browse recommendations must keep the variants in the main power card.
pub(crate) fn panel_matches_active_game(
    panel: &companion_core::live_board::PanelView,
    in_game: bool,
    mode: Option<ItemMode>,
    champion: Option<i64>,
) -> bool {
    let Some(mode) = mode else {
        return false;
    };
    if mode_of(in_game, Some(mode)).is_none() {
        return false;
    }
    champion.is_some_and(|champion| panel_matches(panel, mode, champion))
}

#[derive(Clone, PartialEq)]
enum ProLoad {
    Idle,
    Loading,
    Ready(Vec<ProMatch>),
    Error,
}

fn item_name(assets: &companion_core::assets_url::Assets, id: i64) -> String {
    assets
        .items
        .as_ref()
        .and_then(|items| items.get(&id))
        .map(|item| item.name.clone())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| format!("Item {id}"))
}

#[component]
fn ProSelection(
    champion_id: i64,
    champion_name: String,
    context_key: String,
    assets: Rc<companion_core::assets_url::Assets>,
    lang: companion_core::i18n::Lang,
) -> Element {
    let load = use_signal(|| ProLoad::Idle);
    let selected = use_signal(|| 0usize);
    let sequence = use_hook(|| Rc::new(Cell::new(0u64)));
    let expected_key = use_hook(|| Rc::new(RefCell::new(context_key.clone())));
    {
        let expected_key = expected_key.clone();
        let sequence = sequence.clone();
        let mut load = load;
        let mut selected = selected;
        let next_key = context_key.clone();
        use_effect(move || {
            if *expected_key.borrow() != next_key {
                *expected_key.borrow_mut() = next_key.clone();
                sequence.set(sequence.get().wrapping_add(1));
                selected.set(0);
                load.set(ProLoad::Idle);
            }
        });
    }

    let start = {
        let backend = use_context::<AppState>().backend();
        let sequence_for_click = sequence.clone();
        let sequence_for_request = sequence.clone();
        let expected_key_for_click = expected_key.clone();
        let expected_key_for_request = expected_key.clone();
        let request_assets = assets.clone();
        let mut load = load;
        move |_| {
            if matches!(&*load.peek(), ProLoad::Loading) {
                return;
            }
            let Some(slug) = request_assets
                .champ_by_id(champion_id)
                .map(|champ| champ.slug.clone())
            else {
                load.set(ProLoad::Error);
                return;
            };
            let seq = sequence_for_click.get().wrapping_add(1);
            sequence_for_click.set(seq);
            let key = expected_key_for_click.borrow().clone();
            load.set(ProLoad::Loading);
            let backend = backend.clone();
            let expected_key = expected_key_for_request.clone();
            let sequence = sequence_for_request.clone();
            spawn(async move {
                let result = fetch_probuilds(
                    backend.as_ref(),
                    json!({ "slug": slug, "championId": champion_id }),
                )
                .await;
                if sequence.get() != seq || *expected_key.borrow() != key {
                    return;
                }
                load.set(match result {
                    Ok(response) if !response.matches.is_empty() => {
                        ProLoad::Ready(response.matches)
                    }
                    Ok(_) => ProLoad::Ready(Vec::new()),
                    Err(_) => ProLoad::Error,
                });
            });
        }
    };

    let current = match load.read().clone() {
        ProLoad::Ready(matches) => matches,
        _ => Vec::new(),
    };
    let chosen = current.get(*selected.read()).cloned();
    let pro_label = i18n_ctx::tr(lang, "rec.probuilds").into_owned();
    let build_label = i18n_ctx::tr(lang, "live.activeBuild").into_owned();
    rsx! {
        section { class: "alt-pro", id: "live-alt-pro",
            h3 { "data-i18n": "rec.probuilds", {i18n_ctx::tr(lang, "rec.probuilds").as_ref()} }
            p { class: "settings-hint", "data-i18n": "live.proComparison", {i18n_ctx::tr(lang, "live.proComparison").as_ref()} }
            button {
                id: "live-alt-pro-load",
                class: "mini",
                "type": "button",
                disabled: matches!(load.read().clone(), ProLoad::Loading),
                onclick: start,
                if matches!(load.read().clone(), ProLoad::Loading) {
                    {i18n_ctx::tr(lang, "rec.probuildsLoading").as_ref()}
                } else {
                    {i18n_ctx::tr(lang, "rec.probuilds").as_ref()}
                }
            }
            if matches!(load.read().clone(), ProLoad::Error) {
                p { class: "settings-hint alt-pro-error", "data-i18n": "state.error", {i18n_ctx::tr(lang, "state.error").as_ref()} }
            }
            if !current.is_empty() {
                div { class: "alt-pro-choices", role: "listbox", "aria-label": "{pro_label}",
                    for (index, pro) in current.iter().enumerate() {
                        button {
                            class: if index == *selected.read() { "alt-pro-choice selected" } else { "alt-pro-choice" },
                            "type": "button",
                            role: "option",
                            "aria-selected": if index == *selected.read() { "true" } else { "false" },
                            onclick: {
                                let mut selected = selected;
                                move |_| selected.set(index)
                            },
                            span { class: "alt-pro-who", "{pro.name.clone().unwrap_or_else(|| champion_name.clone())}" }
                            span { class: "alt-pro-team", "{pro.team.clone().unwrap_or_default()}" }
                            div { class: "alt-pro-icons",
                                for id in pro.final_build.iter().take(3).copied() {
                                    FallbackImg { class: "pb-item".to_owned(), title: item_name(&assets, id), primary: crate::builds::icon_fallback(&assets, id) }
                                }
                            }
                        }
                    }
                }
            }
            if let Some(pro) = chosen {
                div { class: "alt-pro-detail", id: "live-alt-pro-detail",
                    h4 { "{pro.name.clone().unwrap_or_else(|| champion_name.clone())}" }
                    if !pro.final_build.is_empty() {
                        div { class: "alt-pro-build", "aria-label": "{build_label}",
                            for id in pro.final_build.iter().take(7).copied() {
                                FallbackImg { class: "pb-item".to_owned(), title: item_name(&assets, id), primary: crate::builds::icon_fallback(&assets, id) }
                            }
                        }
                    }
                    if !pro.skill_order.is_empty() {
                        div { class: "alt-pro-skills",
                            h4 { "data-i18n": "profile.match.skillOrder", {i18n_ctx::tr(lang, "profile.match.skillOrder").as_ref()} }
                            SkillMatrix { order: pro.skill_order.clone() }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub(crate) fn Alternate() -> Element {
    let state = use_context::<AppState>();
    let mut selected = use_signal(|| None);
    let facts = state.overlay.facts();
    let Some((mode, label)) = mode_of(
        state.in_game(),
        facts.match_context.as_ref().map(|ctx| ctx.mode),
    ) else {
        return rsx! {};
    };
    let lang = state.lang();
    let assets = state.data.static_data.read_assets();
    let panel = {
        let board = state.board.board.read();
        board.panel.clone()
    };
    let Some(context) = facts.match_context.clone() else {
        return rsx! {};
    };
    let champion_id = context.champion_id.unwrap_or_default();
    let champion = assets
        .champ_by_id(champion_id)
        .map(|champ| champ.name.clone())
        .or(facts.live_champion)
        .unwrap_or_default();
    let panel_current = panel_matches(&panel, context.mode, champion_id);
    let context_key = format!(
        "{:?}|{:?}|{:?}|{:?}",
        context.mode, context.map_id, context.mode_variant, context.champion_id
    );
    let key = (context.mode, champion_id);
    let selected_index = selected
        .read()
        .as_ref()
        .filter(|(owner, index)| *owner == key && *index < panel.variants.len())
        .map_or(0, |(_, index)| *index);
    let choose = Callback::new(move |index: usize| selected.set(Some((key, index))));
    let standard_label = i18n_ctx::tr(lang, "live.standardBuild").into_owned();
    rsx! {
        section {
            id: match mode { "aram" => "live-aram", "mayhem" => "live-alt-mayhem", _ => "live-arena" },
            class: "alt-live card full-width",
            "data-mode": mode,
            "data-champion": "{champion}",
            h2 { class: "alt-live-heading",
                span { class: "tag alt-mode", "data-i18n": label, {i18n_ctx::tr(lang, label).as_ref()} }
                span { class: "alt-champion", "{champion}" }
            }
            div { class: "alt-live-grid",
                div { class: "alt-live-build",
                    items::Items { panel: panel.clone(), lang, selected: selected_index, valid: panel_current }
                    if panel_current && !panel.variants_hidden && !panel.variants.is_empty() {
                        section { class: "alt-variants", id: "live-alt-standard",
                            h3 { "data-i18n": "live.standardBuild", {i18n_ctx::tr(lang, "live.standardBuild").as_ref()} }
                            div { class: "alt-core-choices", role: "listbox", "aria-label": "{standard_label}",
                                for (index, variant) in panel.variants.iter().enumerate() {
                                    button {
                                        class: if index == selected_index { "build-variant alt-core-choice selected" } else { "build-variant alt-core-choice" },
                                        "type": "button",
                                        role: "option",
                                        "aria-selected": if index == selected_index { "true" } else { "false" },
                                        onclick: move |_| choose.call(index),
                                        div { class: "build-variant-head",
                                            span { class: "build-variant-name", "{variant.name}" }
                                            if let Some(stat) = variant.stat.clone() { StatPaint { stat } }
                                        }
                                        IconRow { parts: variant.icons.clone() }
                                    }
                                }
                            }
                        }
                    }
                    if panel_current {
                        if let companion_core::live_board::SkillsHost::Grid(skills) = &panel.skills {
                            section { class: "alt-item-group",
                                h3 { "data-i18n": "live.abilityOrder", {i18n_ctx::tr(lang, "live.abilityOrder").as_ref()} }
                                crate::champs::detail::skills::SkillGrid { skills: skills.clone() }
                            }
                        }
                        if !panel.augments_hidden && !panel.augments.is_empty() {
                            augments::ChampionAugments { rows: panel.augments.clone(), champion: champion.clone(), lang }
                        }
                    }
                }
                div { class: "alt-live-side",
                    if mode == "aram" || mode == "mayhem" { crate::live::damage::TeamDamage {} }
                    if panel_current {
                        ProSelection { champion_id, champion_name: champion.clone(), context_key, assets: assets.clone(), lang }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alternate_requires_a_running_game_and_verified_mode() {
        assert_eq!(mode_of(false, Some(ItemMode::Aram)), None);
        assert_eq!(mode_of(true, None), None);
        assert_eq!(mode_of(true, Some(ItemMode::Unknown)), None);
        assert_eq!(mode_of(true, Some(ItemMode::Rift)), None);
        assert_eq!(
            mode_of(true, Some(ItemMode::Aram)),
            Some(("aram", "queue.aram"))
        );
        assert_eq!(
            mode_of(true, Some(ItemMode::Mayhem)),
            Some(("mayhem", "queue.mayhem"))
        );
        assert_eq!(
            mode_of(true, Some(ItemMode::Arena)),
            Some(("arena", "queue.arena"))
        );
    }
}
