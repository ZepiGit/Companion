//! The gold curve of a match detail (`appendGoldPanel`, ui/profile-view.js:
//! 1099): the player's gold over time as an SVG line chart with a marker on
//! every kill, from the Riot V5 timeline. Without a Riot key or a backfill
//! there are no gold frames, and the panel is left out entirely.

use companion_core::i18n::Lang;
use companion_core::profile_history::gold::gold_curve;
use dioxus::prelude::*;

use super::state::TimelineView;
use super::{spawn_timeline_v5, ShapeNode};
use crate::i18n_ctx;
use crate::profile::lang_code;
use crate::state::AppState;

/// `.md-gold-panel`: title, the curve and the two labels under it.
#[component]
pub fn GoldPanel(game_id: i64, participant_id: i64, lang: Lang) -> Element {
    let app = use_context::<AppState>();
    use_hook({
        let app = app.clone();
        move || spawn_timeline_v5(&app, game_id)
    });
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let TimelineView::Ready(Some(timeline)) = app.profile.history.read().timeline_v5(game_id)
    else {
        return rsx! {};
    };
    let Some(curve) = timeline
        .participant(participant_id)
        .and_then(|participant| gold_curve(participant, lang_code(lang), &t))
    else {
        return rsx! {};
    };
    rsx! {
        div { class: "md-gold-panel",
            div { class: "md-skill-title", "data-i18n": "profile.match.goldCurve", {t("profile.match.goldCurve")} }
            svg {
                class: "md-gold-svg",
                view_box: "0 0 600 110",
                role: "img",
                "aria-label": "{curve.aria}",
                for (index, shape) in curve.shapes.iter().cloned().enumerate() {
                    ShapeNode { key: "{index}", shape }
                }
            }
            div { class: "md-gold-labels",
                span { "{curve.minutes}" }
                span { "{curve.peak}" }
            }
        }
    }
}
