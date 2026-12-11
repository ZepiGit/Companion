//! The skill panel of a match detail (`appendSkillPanel`, ui/profile-view.js:
//! 1023): the max priority as a chain of ability tiles, the levels the ultimate
//! was taken at, and the 18-level grid. It reads the match timeline, loaded
//! once per game for the whole session; without a single skill point — or
//! when the request failed — the panel is removed instead of showing a fake.

use companion_core::i18n::Lang;
use companion_core::profile_history::skills::skill_panel;
use dioxus::prelude::*;

use super::spawn_timeline;
use super::state::TimelineView;
use crate::i18n_ctx;
use crate::image::FallbackImg;
use crate::profile::use_snapshot_assets;
use crate::state::AppState;

/// Levels in the game, and the length of the skill order the core model
/// builds (`full_skill_order` pads to exactly this many entries).
const LEVEL_COUNT: usize = 18;

/// One ability tile: the real ability image (from championFull.json, with the
/// retry of every image) and the letter as a permanent fallback and key hint.
#[component]
fn AbilityTile(champion_id: Option<i64>, ability: &'static str, small: bool) -> Element {
    let assets = use_snapshot_assets();
    let url = champion_id.and_then(|id| {
        let champion = assets.champ_by_id(id)?;
        assets.ability_icon_url_of(champion, ability)
    });
    rsx! {
        span {
            class: if small { "md-abil sm" } else { "md-abil" },
            style: "--ac: var(--sk-{ability.to_lowercase()})",
            title: "{ability}",
            if url.is_some() {
                FallbackImg { class: "md-abil-image".to_owned(), title: ability.to_owned(), primary: url }
            }
            b { "{ability}" }
        }
    }
}

/// `.md-skill-panel`: loading note, then the priority and the grid.
#[component]
pub fn SkillPanel(
    game_id: i64,
    participant_id: i64,
    champion_id: Option<i64>,
    lang: Lang,
) -> Element {
    let app = use_context::<AppState>();
    use_hook({
        let app = app.clone();
        move || spawn_timeline(&app, game_id)
    });
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let view = app.profile.history.read().timeline(game_id);
    let timeline = match view {
        TimelineView::Loading => {
            return rsx! {
                div { class: "md-skill-panel",
                    div { class: "match-detail-note", {t("profile.detail.loading")} }
                }
            };
        }
        TimelineView::Ready(Some(timeline)) => timeline,
        TimelineView::Ready(None) | TimelineView::Failed => return rsx! {},
    };
    let Some(panel) = skill_panel(timeline.skills_of(participant_id), &t) else {
        return rsx! {};
    };
    rsx! {
        div { class: "md-skill-panel",
            div { class: "md-skill-lead",
                div { class: "md-skill-title", "data-i18n": "profile.match.skillOrder", {t("profile.match.skillOrder")} }
                if let Some(sub) = panel.sub.clone() {
                    div { class: "md-skill-sub", "{sub}" }
                }
                if !panel.priority.is_empty() {
                    // Duplicates the grid label.
                    div { class: "md-skill-prio", "aria-hidden": "true",
                        for (index, ability) in panel.priority.iter().copied().enumerate() {
                            AbilityTile { key: "t{index}", champion_id, ability, small: false }
                            if index + 1 < panel.priority.len() {
                                span { key: "a{index}", class: "md-skill-arrow", "\u{203a}" }
                            }
                        }
                    }
                }
            }
            div { class: "md-skill-grid", role: "img", "aria-label": "{panel.aria}",
                span {}
                for level in 1..=LEVEL_COUNT {
                    span { key: "lv{level}", class: "lv", "{level}" }
                }
                for ability in ["Q", "W", "E", "R"] {
                    AbilityTile { key: "k{ability}", champion_id, ability, small: true }
                    for level in 0..LEVEL_COUNT {
                        {
                            let taken = panel.order[level] == ability;
                            rsx! {
                                span {
                                    key: "{ability}{level}",
                                    class: if taken { format!("md-skill-cell on sk-{ability}") } else { "md-skill-cell".to_owned() },
                                    if taken { "{ability}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
