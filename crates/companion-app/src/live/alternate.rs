//! Game-owned alternate-mode surface. It never follows the champion or mode
//! selected on the Champs page. The session owns fetches and their generations;
//! the board owns the recommendation, offers and picks that passed those guards.

mod augments;
mod items;

use companion_core::items::ItemMode;
use companion_core::live_board::arena::{ArenaDecision, ArenaPriority};
use companion_core::live_board::TierScope;
use companion_core::rec_model::recommendation_mode;
use dioxus::prelude::*;

use crate::builds::icon_fallback;
use crate::champs::detail::arena::{arena_data, has_picks, ArenaGroups};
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

/// One owned item or marked augment that carries a direction. Items show their
/// icon; augments have no catalog icon here, so a short kind label tells them
/// apart without relying on colour.
#[component]
fn ArenaEvidence(name: String, icon: Option<String>, augment: Option<String>) -> Element {
    rsx! {
        li { class: "arena-evidence",
            if let Some(kind) = augment {
                span { class: "arena-evidence-kind", "{kind}" }
            } else {
                FallbackImg { class: "arena-evidence-icon".to_owned(), title: String::new(), alt: Some(String::new()), primary: icon }
            }
            span { class: "arena-evidence-name", "{name}" }
        }
    }
}

#[component]
fn ArenaDecisionView(decision: ArenaDecision, lang: companion_core::i18n::Lang) -> Element {
    let tr = |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let state = use_context::<AppState>();
    let assets = state.data.static_data.read_assets();
    let on_action = super::LiveBoardHandle::act_callback(state.clone());
    let current_offer_key = state
        .board
        .board
        .read()
        .mayhem
        .offer
        .as_ref()
        .map(|offer| offer.key.clone());
    let augment = tr("mayhem.augment");
    let ArenaDecision {
        direction,
        target,
        skill,
        mut priorities,
        picks,
        reason,
    } = decision;
    // Marks are corrected here, including earlier offers. A direction already
    // names its evidence, so those marks get only a quiet removal control.
    let evidence: Vec<i64> = direction
        .iter()
        .flat_map(|item| item.augments.iter().map(|named| named.id))
        .collect();
    // The list reads as a priority: ranked rows first in rank order, unranked
    // rows after them in offer order (the sort is stable).
    priorities.sort_by_key(|priority| (priority.rank.is_none(), priority.rank));
    let side = target.is_some() || skill.is_some();
    rsx! {
        section { id: "live-arena-decision", class: "arena-decision", "aria-labelledby": "live-arena-decision-title",
            h3 { id: "live-arena-decision-title", class: "arena-decision-title", {tr("live.arena.decision.title")} }
            // The lead answers "where is my build going"; the side column with
            // the next item and the skill exists only when one of them does, so
            // a decision without them leaves no empty column behind.
            div { class: "arena-decision-main",
                div { class: "arena-decision-lead",
                    if let Some(reason) = reason {
                        p { class: "arena-decision-note settings-hint", "data-arena-note": reason, {tr(reason)} }
                    }
                    if !direction.is_empty() {
                        div { class: "arena-decision-block", "data-arena-section": "direction",
                            h4 { class: "arena-decision-label", {tr("live.arena.direction")} }
                            ul { class: "arena-direction-list",
                                for item in direction {
                                    li { class: "arena-direction", "data-arena-direction": item.trait_kind.key(), "data-arena-reason": item.trait_kind.key(),
                                        strong { class: "arena-direction-name", {tr(item.trait_kind.label_key())} }
                                        ul { class: "arena-reasons", "aria-label": tr("live.arena.why"),
                                            for owned in item.items {
                                                ArenaEvidence { name: owned.name, icon: icon_fallback(&assets, owned.id), augment: None }
                                            }
                                            for pick in item.augments {
                                                ArenaEvidence { name: pick.name, icon: None, augment: Some(augment.clone()) }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if !picks.is_empty() {
                        div { class: "arena-decision-block arena-decision-inline", "data-arena-section": "picks",
                            h4 { class: "arena-decision-label", {tr("live.arena.picks")} }
                            ul { class: "arena-picks-marked",
                                for pick in picks {
                                    li { "data-arena-pick": "{pick.id}",
                                        if !evidence.contains(&pick.id) {
                                            "{pick.name}"
                                            span { class: "settings-hint",
                                                " · "
                                                if pick.traits.is_empty() {
                                                    {tr("live.arena.picks.unchecked")}
                                                } else {
                                                    {names(&pick.traits.iter().map(|t| tr(t.label_key())).collect::<Vec<_>>())}
                                                }
                                            }
                                        }
                                        if current_offer_key.as_ref() != Some(&pick.key) {
                                            button {
                                                class: "mini arena-unmark",
                                                r#type: "button",
                                                "aria-label": format!("{}: {}", tr("live.augments.unmark"), pick.name),
                                                onclick: move |_| on_action.call(super::board::CardAction::UnmarkPick {
                                                    key: pick.key.clone(),
                                                }),
                                                {tr("live.augments.unmark")}
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if side {
                    div { class: "arena-decision-side",
                        if let Some(target) = target {
                            div { class: "arena-decision-block", "data-arena-section": "next",
                                h4 { class: "arena-decision-label", {tr("live.arena.next")} }
                                div { class: "arena-target",
                                    FallbackImg { class: "arena-target-icon".to_owned(), title: String::new(), alt: Some(String::new()), primary: icon_fallback(&assets, target.id) }
                                    div { class: "arena-target-text",
                                        strong { "data-arena-target": "{target.id}", "{target.name}" }
                                        p { class: "arena-target-why settings-hint",
                                            if let Some(fits) = target.fits {
                                                {tr(target.source_key()).replace("{d}", &tr(fits.label_key()))}
                                            } else {
                                                {tr(target.source_key())}
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        if let Some(skill) = skill {
                            // One line: the priority key, then the next point when
                            // the observed ranks prove it.
                            p { class: "arena-skill-line", "data-arena-section": "skill", "data-arena-skill": "{skill.key}",
                                span { class: "arena-decision-label", {tr("live.arena.skill")} }
                                span { class: "arena-skill-letter", "{skill.key}" }
                                if let Some(next) = skill.next {
                                    span { class: "arena-skill-next", {tr("live.arena.skillNext").replace("{k}", &next.to_string())} }
                                }
                            }
                        }
                    }
                }
            }
            if !priorities.is_empty() {
                div { id: "live-arena-priorities", class: "arena-decision-block", "data-arena-section": "priority",
                    h4 { class: "arena-decision-label", {tr("live.arena.priority")} }
                    ol { class: "arena-priority-list",
                        for priority in priorities {
                            ArenaPriorityRow { priority, lang }
                        }
                    }
                }
            }
        }
    }
}

/// Labels joined for one line ("Damage, Health").
fn names(labels: &[String]) -> String {
    labels.join(", ")
}

#[component]
fn ArenaPriorityRow(priority: ArenaPriority, lang: companion_core::i18n::Lang) -> Element {
    let tr = |key: &str| i18n_ctx::tr(lang, key).into_owned();
    // Only a marked row or one that fits the direction has a reason; a row
    // known by its tier alone says nothing the badge does not.
    let label = priority.reason.map(|reason| match priority.fits {
        Some(fits) => tr(reason).replace("{d}", &tr(fits.label_key())),
        None => tr(reason),
    });
    let reason_class = if priority.marked {
        "arena-priority-reason arena-priority-marked"
    } else {
        "arena-priority-reason"
    };
    // Tiers of different populations are not comparable; the badge names its
    // population so an unranked row still explains its letter.
    let scope = priority.scope.map(|scope| {
        tr(match scope {
            TierScope::Champion => "overlay.augments.championTierShort",
            TierScope::Mode => "overlay.augments.modeTierShort",
        })
    });
    rsx! {
        li { class: "arena-priority",
            "data-arena-priority": priority.rank.map_or_else(|| "unranked".to_owned(), |rank| rank.to_string()),
            "data-arena-id": priority.id.map(|id| id.to_string()),
            "data-marked": priority.marked,
            span { class: "arena-priority-rank", "aria-hidden": priority.rank.is_none().then_some("true"),
                {priority.rank.map_or_else(|| "\u{2013}".to_owned(), |rank| rank.to_string())}
            }
            if let Some(tier) = priority.tier {
                span { class: "tier-badge t-{tier}", title: scope.clone(), "{tier}" }
            } else {
                span { class: "tier-badge tier-none", title: tr("overlay.augments.badgeUnrated"), "\u{2013}" }
            }
            span { class: "arena-priority-name", "{priority.name}" }
            if let Some(label) = label {
                span { class: "{reason_class}", "data-arena-marked": priority.marked.then_some("true"), "{label}" }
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
    let champion_augments = panel.alt_owned
        && !panel.augments_hidden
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
            if mode == "aram" { super::damage::AramNeeds {} }
            if mode == "arena" {
                if let Some(decision) = panel.arena_decision.clone() {
                    ArenaDecisionView { decision, lang }
                }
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
                if mode == "aram" || mode == "mayhem" {
                    div { class: "alt-live-side", super::damage::TeamDamage {} }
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
