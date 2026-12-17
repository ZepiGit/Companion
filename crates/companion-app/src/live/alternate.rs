//! Game-owned alternate-mode surface. It never follows the champion or mode
//! selected on the Champs page. The session owns fetches and their generations;
//! the board owns the recommendation, offers and picks that passed those guards.

mod augments;
mod items;

use std::rc::Rc;

use companion_core::items::ItemMode;
use companion_core::rec_model::recommendation_mode;
use companion_ipc::payloads::ProMatch;
use dioxus::prelude::*;
use serde_json::json;

use crate::builds::probuilds_card::SkillMatrix;
use crate::champs::detail::arena::{arena_data, has_picks, ArenaGroups};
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

#[derive(Default)]
pub(super) enum ProLoad {
    #[default]
    Idle,
    Loading,
    Ready(Vec<ProMatch>),
    Error,
}

fn pro_match_key(pro: &ProMatch) -> String {
    pro.match_id
        .as_ref()
        .filter(|value| !value.is_null())
        .map_or_else(
            || {
                serde_json::to_string(&(pro.timestamp, &pro.name, &pro.team, &pro.final_build))
                    .unwrap_or_default()
            },
            |value| value.to_string(),
        )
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
    assets: Rc<companion_core::assets_url::Assets>,
    lang: companion_core::i18n::Lang,
) -> Element {
    let state = use_context::<AppState>();
    let mut choices = state.live.live_choices;
    let start = {
        let backend = state.backend();
        let request_assets = assets.clone();
        move |_| {
            if matches!(choices.peek().pro, ProLoad::Loading) {
                return;
            }
            // The backend keys the feed on the champion ID; the slug only
            // keeps the command's argument shape.
            let slug = request_assets
                .champ_by_id(champion_id)
                .map(|champ| champ.slug.clone())
                .unwrap_or_default();
            let key = choices.peek().context.clone();
            choices.write().pro = ProLoad::Loading;
            let backend = backend.clone();
            // A tab switch unmounts this component, but not the match's request.
            dioxus::core::spawn_forever(async move {
                let result = fetch_probuilds(
                    backend.as_ref(),
                    json!({ "slug": slug, "championId": champion_id }),
                )
                .await;
                if choices.peek().context != key {
                    return;
                }
                choices.write().pro = match result {
                    Ok(response) => ProLoad::Ready(response.matches),
                    Err(_) => ProLoad::Error,
                };
            });
        }
    };

    let selection = choices.read();
    let loading = matches!(selection.pro, ProLoad::Loading);
    let current = match &selection.pro {
        ProLoad::Ready(matches) => matches.as_slice(),
        _ => &[],
    };
    let selected = selection
        .pro_match
        .as_deref()
        .and_then(|key| current.iter().position(|pro| pro_match_key(pro) == key))
        .unwrap_or(0);
    let chosen = current.get(selected);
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
                disabled: loading,
                onclick: start,
                if loading {
                    {i18n_ctx::tr(lang, "rec.probuildsLoading").as_ref()}
                } else {
                    {i18n_ctx::tr(lang, "rec.probuilds").as_ref()}
                }
            }
            if matches!(selection.pro, ProLoad::Error) {
                p { class: "settings-hint alt-pro-error", "data-i18n": "state.error", {i18n_ctx::tr(lang, "state.error").as_ref()} }
            }
            if !current.is_empty() {
                div { class: "alt-pro-choices", role: "listbox", "aria-label": "{pro_label}",
                    for (index, pro) in current.iter().enumerate() {
                        button {
                            class: if index == selected { "alt-pro-choice selected" } else { "alt-pro-choice" },
                            "type": "button",
                            role: "option",
                            "aria-selected": if index == selected { "true" } else { "false" },
                            onclick: {
                                let key = pro_match_key(pro);
                                move |_| choices.write().pro_match = Some(key.clone())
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
            if matches!(&selection.pro, ProLoad::Ready(matches) if matches.is_empty()) {
                div { class: "rec-empty", "data-i18n": "builds.proEmpty", {i18n_ctx::tr(lang, "builds.proEmpty").as_ref()} }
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
    let mut choices = state.live.live_choices;
    let facts = state.overlay.facts();
    let Some((mode, label)) = mode_of(
        state.in_game(),
        facts.match_context.as_ref().map(|ctx| ctx.mode),
    ) else {
        return rsx! {};
    };
    let lang = state.lang();
    let assets = state.data.static_data.read_assets();
    let board = state.board.board.read();
    let panel = &board.panel;
    let Some(context) = facts.match_context.clone() else {
        return rsx! {};
    };
    let champion_id = context.champion_id.unwrap_or_default();
    let champion = assets
        .champ_by_id(champion_id)
        .map(|champ| champ.name.clone())
        .or(facts.live_champion)
        .unwrap_or_default();
    let panel_current = panel_matches(panel, context.mode, champion_id);
    let selected_index = choices
        .read()
        .variant_ids
        .as_ref()
        .and_then(|ids| {
            panel
                .rec
                .as_ref()?
                .get("core")?
                .as_array()?
                .iter()
                .take(panel.variants.len())
                .position(|core| core.get("ids") == Some(ids))
        })
        .unwrap_or(0);
    let live_board = state.board.board;
    let choose = Callback::new(move |index: usize| {
        let board = live_board.peek();
        choices.write().variant_ids = board
            .panel
            .rec
            .as_ref()
            .and_then(|rec| rec.get("core")?.get(index)?.get("ids"))
            .cloned();
    });
    let standard_label = i18n_ctx::tr(lang, "live.standardBuild").into_owned();
    // The provider's Arena picks replace the generic purchase rows only when
    // the board accepted the recommendation for this game; without them the
    // generic list below stays the Arena fallback.
    let arena = if mode == "arena" && panel_current {
        panel.rec.as_ref().and_then(arena_data).cloned()
    } else {
        None
    };
    let skills = match &panel.skills {
        companion_core::live_board::SkillsHost::Grid(skills) => Some(skills),
        _ => None,
    };
    // The champion-tier list stays only where the Arena picks carry no augments.
    let champion_augments = !panel.augments_hidden
        && !panel.augments.is_empty()
        && arena
            .as_ref()
            .is_none_or(|data| !has_picks(data, "augments"));
    let arena_shown = arena.is_some();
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
                    if let Some(data) = arena {
                        section { class: "alt-items", id: "live-items-build",
                            h3 { "data-i18n": "rec.arena.picks", {i18n_ctx::tr(lang, "rec.arena.picks").as_ref()} }
                            ArenaGroups {
                                data,
                                skills: skills.cloned(),
                                show_completed: true,
                                show_starting: true,
                                show_skills: true,
                                builds: false,
                                lang,
                            }
                        }
                    } else {
                        items::Items { panel: panel.clone(), lang, selected: selected_index, valid: panel_current }
                    }
                    if !arena_shown && panel_current && !panel.variants_hidden && !panel.variants.is_empty() {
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
                    if panel_current && !arena_shown {
                        if let Some(skills) = skills {
                            section { class: "alt-item-group",
                                h3 { "data-i18n": "live.abilityOrder", {i18n_ctx::tr(lang, "live.abilityOrder").as_ref()} }
                                crate::champs::detail::skills::SkillGrid { skills: skills.clone() }
                            }
                        }
                    }
                    if champion_augments {
                        augments::ChampionAugments { rows: panel.augments.clone(), champion: champion.clone(), lang }
                    }
                }
                div { class: "alt-live-side",
                    if mode == "aram" || mode == "mayhem" { crate::live::damage::TeamDamage {} }
                    if champion_id > 0 {
                        ProSelection { champion_id, champion_name: champion.clone(), assets: assets.clone(), lang }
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
    fn pro_rows_keep_identity_when_provider_reorders_them() {
        let first: ProMatch =
            serde_json::from_value(json!({ "matchId": 101, "name": "First" })).unwrap();
        let second: ProMatch =
            serde_json::from_value(json!({ "matchId": 202, "name": "Second" })).unwrap();
        let selected = pro_match_key(&first);
        let reordered = [second, first];
        assert_eq!(
            reordered
                .iter()
                .position(|row| pro_match_key(row) == selected),
            Some(1)
        );
    }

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
