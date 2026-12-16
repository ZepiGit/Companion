use crate::i18n_ctx::tr;
use crate::state::AppState;
use companion_core::i18n::Lang;
use companion_core::live_board::DamageShare;
use dioxus::prelude::*;

#[component]
pub(super) fn TeamDamage() -> Element {
    let state = use_context::<AppState>();
    let lang = state.lang();
    let [ally, enemy] = *state.damage.read();
    rsx! {
        section { id: "team-damage", class: "card full-width", "aria-labelledby": "team-damage-title",
            h2 { id: "team-damage-title", {tr(lang, "live.damage.title").as_ref()} }
            div { class: "team-damage-grid",
                {row(lang, "ally", "draft.ally", ally)}
                {row(lang, "enemy", "draft.enemy", enemy)}
            }
        }
    }
}

fn row(lang: Lang, side: &str, team: &str, damage: Option<DamageShare>) -> Element {
    let (source, label) = match damage {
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
            if let Some(share) = damage {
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
            }
            small { {tr(lang, label).as_ref()} }
        }
    }
}
