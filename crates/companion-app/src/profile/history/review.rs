//! The review of a match detail: the stored numbers of the opened match side
//! by side (rates of the own row, shares of the team, skill priority, gold at
//! fixed minutes and death times). It reads the detail and the two timeline
//! caches the skill and gold panels already use, so it adds no request of its
//! own kind. Every value the stored data cannot give shows `–`.

use std::rc::Rc;

use companion_core::i18n::Lang;
use companion_core::profile_history::data::{HistoryRow, MatchDetail};
use companion_core::profile_history::detail::{detail_context, participants_of};
use companion_core::profile_history::review::{review, ReviewInput};
use dioxus::prelude::*;

use super::state::TimelineView;
use super::{spawn_timeline, spawn_timeline_v5};
use crate::i18n_ctx;
use crate::state::AppState;

/// `.md-review`: the title and one label/value line per stat. Nothing is
/// drawn without a known own player.
#[component]
pub(crate) fn ReviewPanel(
    row: HistoryRow,
    detail: Rc<MatchDetail>,
    me: Option<usize>,
    game_id: i64,
    lang: Lang,
) -> Element {
    let app = use_context::<AppState>();
    let participant_id = me
        .and_then(|index| participants_of(&detail).get(index))
        .and_then(|part| part.participant_id.get());
    use_hook({
        let app = app.clone();
        move || {
            // The caches hold one request per game; a mounted skill or gold
            // panel of the same game shares them.
            if participant_id.is_some() {
                spawn_timeline(&app, game_id);
                spawn_timeline_v5(&app, game_id);
            }
        }
    });
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let history = app.profile.history.read();
    let history_rows = match &history.body {
        super::state::HistoryBody::Matches { rows, .. } => rows.as_slice(),
        _ => &[],
    };
    let timeline = history.timeline(game_id);
    let v5 = history.timeline_v5(game_id);
    let timeline = match &timeline {
        TimelineView::Ready(Some(timeline)) => Some(&**timeline),
        _ => None,
    };
    let (v5_view, v5_known) = match &v5 {
        TimelineView::Ready(Some(v5)) => (Some(&**v5), true),
        TimelineView::Loading => (None, true),
        _ => (None, false),
    };
    let context = detail_context(&row, &detail);
    let input = ReviewInput {
        row: &row,
        detail: &detail,
        me,
        timeline,
        v5: v5_view,
        history: history_rows,
        context: &context,
        lang: lang.code(),
    };
    let Some(model) = review(&input, &t) else {
        return rsx! {};
    };
    rsx! {
        section { class: "md-review",
            div { class: "md-skill-title", {t("profile.review.title")} }
            dl { class: "md-review-list",
                for stat in model.stats {
                    div { key: "{stat.label}", class: "md-review-line",
                        dt { {t(stat.label)} }
                        dd { "{stat.value}" }
                    }
                }
                for insight in &model.insights {
                    div { class: "md-review-line md-review-insight",
                        dt { {t(insight.metric)} ": {insight.current}" }
                        dd { {t("profile.review.baseline").replace("{avg}", &insight.average).replace("{n}", &insight.sample.to_string())} }
                    }
                }
            }
            if model.insights.is_empty() {
                p { class: "md-review-note", {t("profile.review.noBaseline")} }
            }
            if let Some(goal) = &model.goal {
                p { class: "md-review-goal",
                    b { {t("profile.review.nextGoal")} ": " }
                    {t(match goal.metric {
                        "profile.csmin" => "profile.review.goalCs",
                        "profile.review.visionMin" => "profile.review.goalVision",
                        "profile.gpm" => "profile.review.goalGold",
                        _ => "profile.review.goalDamage",
                    }).replace("{avg}", &goal.average)}
                }
            }
            if !v5_known {
                p { class: "md-review-note", {t("profile.review.timelineMissing")} }
            }
        }
    }
}
