use companion_core::i18n::Lang;
use companion_core::live_board::aram::{Need, NeedKind};
use companion_core::live_board::facts::{Channel, SideFacts};
use companion_core::rec_model::locale_number;
use dioxus::prelude::*;

use crate::i18n_ctx::tr;
use crate::state::AppState;

#[component]
pub(super) fn TeamDamage() -> Element {
    let state = use_context::<AppState>();
    let lang = state.lang();
    let board = state.board.board.read();
    let [ally, enemy] = &board.team.sides;
    let aram = board.aram.is_some();
    rsx! {
        section { id: "team-damage", class: "card full-width", "aria-labelledby": "team-damage-title",
            h2 { id: "team-damage-title", {tr(lang, "live.damage.title").as_ref()} }
            div { class: "team-damage-grid",
                {row(lang, ally, true, aram, board.team.roster_ok)}
                {row(lang, enemy, false, aram, board.team.roster_ok)}
            }
        }
    }
}

fn consequence(side: &SideFacts, own: bool) -> Option<&'static str> {
    if !side
        .damage?
        .available
        .into_iter()
        .all(|available| available)
    {
        return None;
    }
    Some(match (&side.dominant, own) {
        (Some(Channel::Physical), true) => "live.damage.consequence.ownPhysical",
        (Some(Channel::Magic), true) => "live.damage.consequence.ownMagic",
        (Some(Channel::Physical), false) => "live.damage.consequence.enemyPhysical",
        (Some(Channel::Magic), false) => "live.damage.consequence.enemyMagic",
        (None, _) if side.true_heavy => "live.damage.consequence.true",
        (None, _) => "live.damage.consequence.mixed",
    })
}

fn estimate_source(lang: Lang, facts: &SideFacts) -> String {
    let mut source = match &facts.source_patch {
        Some(patch) => tr(lang, "live.aram.patch").replace("{p}", patch),
        None => tr(lang, "live.aram.unknownPatch").into_owned(),
    };
    if facts.stale == Some(true) {
        source.push_str(" · ");
        source.push_str(&tr(lang, "live.aram.outdated"));
    }
    source
}

fn row(lang: Lang, facts: &SideFacts, own: bool, aram: bool, roster_ok: bool) -> Element {
    let (side, team) = if own {
        ("ally", "draft.ally")
    } else {
        ("enemy", "draft.enemy")
    };
    let (source, label) = match facts.damage {
        Some(d) if d.estimated && d.available.iter().any(|available| !available) => {
            ("estimated-partial", "live.damage.estimatedPartial")
        }
        Some(d) if d.estimated => ("estimated", "live.damage.estimated"),
        Some(d) if d.available.iter().any(|available| !available) => {
            ("observed-partial", "live.damage.partial")
        }
        Some(_) => ("observed", "live.damage.observed"),
        None => ("unavailable", "live.damage.unavailable"),
    };
    rsx! {
        div { class: "team-damage-row", "data-team": "{side}", "data-source": "{source}",
            strong { {tr(lang, team).as_ref()} }
            if let Some(share) = facts.damage {
                div { class: "team-damage-bar", "aria-hidden": "true",
                    for pct in share.percentages {
                        span { style: "width: {pct}%" }
                    }
                }
                div { class: "team-damage-legend",
                    for ((key, pct), available) in ["live.damage.physical", "live.damage.magic", "live.damage.true"].into_iter().zip(share.percentages).zip(share.available) {
                        if available {
                            span { {tr(lang, key).as_ref()} b { " {pct}%" } }
                        }
                    }
                }
                if aram && roster_ok {
                    if let Some(key) = consequence(facts, own) {
                        p { class: "team-damage-consequence",
                            {tr(lang, key).as_ref()}
                            if facts.true_heavy && facts.dominant.is_some() {
                                " " {tr(lang, "live.damage.consequence.true").as_ref()}
                            }
                        }
                    }
                }
            }
            small {
                {tr(lang, label).as_ref()}
                if aram && facts.damage.is_some_and(|share| share.estimated) {
                    " · " {estimate_source(lang, facts)}
                }
            }
        }
    }
}

fn need_row(lang: Lang, need: &Need, sides: &[SideFacts; 2]) -> Element {
    let key = match need.kind {
        NeedKind::EnemyLifesteal => "live.aram.lifesteal",
        NeedKind::EnemyArmor => "live.aram.armor",
        NeedKind::EnemyHealing => "live.aram.healing",
        NeedKind::NoOwnFrontline => "live.aram.frontline",
        NeedKind::EnemyEngage => "live.aram.engage",
        NeedKind::EnemyPoke => "live.aram.poke",
    };
    let side = usize::from(need.kind != NeedKind::NoOwnFrontline);
    // Glyph plus state token: an open need reads as open without colour.
    let open = need.covered != Some(true);
    rsx! {
        li { "data-open": open,
            span { class: "aram-need-mark", "aria-hidden": "true", if open { "!" } else { "\u{2713}" } }
            strong { {tr(lang, key).replace("{n}", &need.n.to_string())} }
            if let Some(covered) = need.covered {
                span { class: "aram-need-cover",
                    {tr(lang, if covered { "live.aram.covered" } else { "live.aram.uncovered" }).as_ref()}
                }
            }
            small {
                if need.estimated {
                    {tr(lang, "live.aram.estimate").as_ref()}
                    " · " {estimate_source(lang, &sides[side])}
                } else {
                    {tr(lang, "live.aram.confirmed").as_ref()}
                }
            }
        }
    }
}

#[component]
pub(crate) fn AramNeeds() -> Element {
    let state = use_context::<AppState>();
    let lang = state.lang();
    let board = state.board.board.read();
    let Some(view) = &board.aram else {
        return rsx! {};
    };
    if view.needs.is_empty() && view.value.is_none() {
        return rsx! {};
    }
    rsx! {
        section { id: "live-aram-needs", "aria-labelledby": "live-aram-needs-title",
            h3 { id: "live-aram-needs-title",
                {tr(lang, if view.needs.is_empty() { "live.aram.value" } else { "live.aram.needs" }).as_ref()}
            }
            if !view.needs.is_empty() {
                ul {
                    for need in &view.needs {
                        {need_row(lang, need, &board.team.sides)}
                    }
                }
            }
            div { id: "live-aram-value",
                if !view.needs.is_empty() {
                    h4 { {tr(lang, "live.aram.value").as_ref()} }
                }
                if let Some(value) = &view.value {
                    dl { class: "aram-value-grid",
                        div { dt { {tr(lang, "draft.ally").as_ref()} } dd { {format!("{} g", locale_number(value.own, lang))} } }
                        div { dt { {tr(lang, "draft.enemy").as_ref()} } dd { {format!("{} g", locale_number(value.enemy, lang))} } }
                        div { "data-sign": if value.delta > 0.0 { "plus" } else if value.delta < 0.0 { "minus" } else { "even" },
                            dt { {tr(lang, "live.aram.delta").as_ref()} }
                            dd { {format!("{} g", crate::live::performance::signed(value.delta, lang))} }
                        }
                    }
                    if value.patch_conflict {
                        small { {tr(lang, "live.aram.conflict").as_ref()} }
                    }
                } else {
                    p { {tr(lang, "live.aram.incomplete").as_ref()} }
                }
            }
            if !board.next.alternatives.is_empty() {
                small { {tr(lang, "live.aram.alternatives").as_ref()} }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use companion_core::live_board::DamageShare;

    #[test]
    fn same_channel_means_different_responses_on_each_side() {
        let mut side = SideFacts {
            dominant: Some(Channel::Physical),
            damage: Some(DamageShare {
                percentages: [60, 35, 5],
                available: [true; 3],
                estimated: false,
            }),
            ..Default::default()
        };
        assert_eq!(
            consequence(&side, true),
            Some("live.damage.consequence.ownPhysical")
        );
        assert_eq!(
            consequence(&side, false),
            Some("live.damage.consequence.enemyPhysical")
        );
        side.dominant = Some(Channel::Magic);
        side.damage.as_mut().unwrap().percentages = [20, 70, 10];
        assert_eq!(
            consequence(&side, false),
            Some("live.damage.consequence.enemyMagic")
        );
        side.damage.as_mut().unwrap().available[2] = false;
        assert_eq!(consequence(&side, false), None);
    }
}
