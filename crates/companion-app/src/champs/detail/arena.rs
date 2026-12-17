//! Arena publishes individual picks, not a sequence of purchases. The Builds
//! page and the live Arena board paint the same `arenaBuild` through
//! [`ArenaGroups`]; only the Builds page owns the customize controls.

use companion_core::format::pct;
use companion_core::i18n::Lang;
use companion_core::profile_collection::allowed_image_url;
use companion_core::rec_model::{
    element_key, element_on, recommendation_mode, HostView, SkillsView,
};
use dioxus::prelude::*;
use serde_json::Value;

use super::{HideButton, Page};
use crate::i18n_ctx::tr;
use crate::image::FallbackImg;
use crate::remount::Remount;
use crate::state::AppState;

const GROUPS: [&str; 4] = ["prismatics", "common", "starting", "augments"];

struct Pick<'a> {
    id: u64,
    name: &'a str,
    icon: &'a str,
    tier: &'a str,
    rate: f64,
}

/// The rows of one group that pass the contract. A row with an unknown tier,
/// a rate outside 0..1 or an icon off the image allowlist is dropped rather
/// than painted half-filled.
fn picks<'a>(data: &'a Value, group: &str) -> impl Iterator<Item = Pick<'a>> {
    data[group]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            Some(Pick {
                id: row["id"].as_u64().filter(|id| *id > 0)?,
                name: row["name"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())?,
                icon: allowed_image_url(row["icon"].as_str()?)?,
                tier: row["tier"]
                    .as_str()
                    .filter(|tier| matches!(*tier, "S" | "A" | "B" | "C" | "D"))?,
                rate: row["pickRate"]
                    .as_f64()
                    .filter(|rate| (0.0..=1.0).contains(rate))?,
            })
        })
}

pub(crate) fn has_picks(data: &Value, group: &str) -> bool {
    picks(data, group).next().is_some()
}

/// The `arenaBuild` of an Arena recommendation, when at least one group holds
/// a valid pick. Without one the caller keeps its generic Arena rendering.
pub(crate) fn arena_data(rec: &Value) -> Option<&Value> {
    let data = rec.get("arenaBuild")?;
    (recommendation_mode(rec) == "ARENA" && GROUPS.iter().any(|group| has_picks(data, group)))
        .then_some(data)
}

pub(super) fn build(builds: bool, page: &Page) -> Option<&Value> {
    if !builds || page.content_hidden {
        return None;
    }
    arena_data(page.last_rec.as_ref()?)
}

/// The Builds page host: the page's recommendation, its skill view and the
/// customize switches of the sections the groups stand in for.
#[component]
pub(super) fn ArenaBuild(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let page = state.data.champs.detail.page.read();
    let Some(data) = page
        .last_rec
        .as_ref()
        .and_then(|rec| rec.get("arenaBuild"))
        .cloned()
    else {
        return rsx! {};
    };
    let skills = page.view.as_ref().and_then(|view| match &view.skills {
        HostView::Content(skills) => Some(skills.clone()),
        _ => None,
    });
    let show_completed = !page.applied.is_hidden("completed");
    let show_skills = !page.applied.is_hidden("skills");
    let epoch = page.render_gen;
    drop(page);
    // Arena can publish only boots here, even when the generic starter section is unavailable.
    let show_starting = element_on(state.prefs().read().get(&element_key("starter")));
    rsx! {
        Remount { epoch,
            ArenaGroups { data, skills, show_completed, show_starting, show_skills, builds: true, lang }
        }
    }
}

/// The Arena picks of one recommendation in the reference layout: prismatic
/// and common items side by side, starting items next to the skill order,
/// augments across the full width. `builds` marks the Builds page, which owns
/// the customize hide buttons and the `#rec-skills` anchor; the live board
/// paints the same groups without either, so neither is duplicated when both
/// tabs are mounted.
#[component]
pub fn ArenaGroups(
    data: Value,
    skills: Option<SkillsView>,
    show_completed: bool,
    show_starting: bool,
    show_skills: bool,
    builds: bool,
    lang: Lang,
) -> Element {
    let completed =
        show_completed && (has_picks(&data, "prismatics") || has_picks(&data, "common"));
    let starting = show_starting && has_picks(&data, "starting");
    let skills = skills.filter(|_| show_skills);
    rsx! {
        div { class: "arena-build",
            if completed {
                div { class: "arena-pair",
                    {group(&data, "prismatics", "rec.arena.prismatics", Some("completed"), builds, lang)}
                    {group(&data, "common", "rec.arena.common", Some("completed"), builds, lang)}
                }
            }
            if starting || skills.is_some() {
                div { class: "arena-pair",
                    if starting {
                        {group(&data, "starting", "rec.arena.starting", Some("starter"), builds, lang)}
                    }
                    if let Some(skills) = &skills {
                        {skill_order(skills, builds, lang)}
                    }
                }
            }
            {group(&data, "augments", "rec.arena.augments", None, builds, lang)}
        }
    }
}

fn group(
    data: &Value,
    id: &'static str,
    label: &'static str,
    elem: Option<&'static str>,
    builds: bool,
    lang: Lang,
) -> Element {
    let mut entries = picks(data, id).peekable();
    if entries.peek().is_none() {
        return rsx! {};
    }
    let elem = elem.filter(|_| builds);
    let tier_label = tr(lang, "rec.itemTierGroup");
    let pick_label = tr(lang, "stat.pickrate");
    let short = tr(lang, "rec.arena.pr");
    rsx! {
        section { "data-arena-group": id, "data-elem": elem,
            if let Some(elem) = elem {
                HideButton { elem, lang }
            }
            h3 { "data-i18n": label, {tr(lang, label).as_ref()} }
            ul { class: "arena-picks",
                for pick in entries {
                    {
                        let rate = pct(pick.rate);
                        let tier = tier_label.replace("{tier}", pick.tier);
                        let title = format!("{} · {tier} · {pick_label} {rate}", pick.name);
                        rsx! {
                            li { class: "arena-pick", "data-tier": "{pick.tier}", "data-id": "{pick.id}", title: "{title}",
                                span { class: "arena-face",
                                    FallbackImg {
                                        class: "arena-icon".to_owned(),
                                        primary: Some(pick.icon.to_owned()),
                                        title: title.clone(),
                                        alt: Some(pick.name.to_owned()),
                                        loading: Some("lazy".to_owned()),
                                    }
                                    // Shown by the stylesheet only when the icon failed for good.
                                    span { class: "arena-icon-fallback", "{pick.name}" }
                                    // The letter is the visual shield; assistive tech reads the
                                    // spelled-out tier next to it instead of a bare "S".
                                    b { class: "arena-shield", "aria-hidden": "true", "{pick.tier}" }
                                }
                                span { class: "sr-only", "{tier}" }
                                span { class: "arena-rate", "{rate}" }
                                abbr { title: "{pick_label}", "{short}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The 18 levels as a table: the champion portrait over the ability icons,
/// the level numbers as column heads and the ability letter where a level
/// takes it.
fn skill_order(skills: &SkillsView, builds: bool, lang: Lang) -> Element {
    rsx! {
        section { "data-arena-group": "skills", "data-elem": builds.then_some("skills"),
            if builds {
                HideButton { elem: "skills", lang }
            }
            h3 { "data-i18n": "rec.skills", {tr(lang, "rec.skills").as_ref()} }
            table { id: builds.then_some("rec-skills"), class: "arena-skills", "aria-label": "{skills.grid_aria}",
                tbody {
                    for row in &skills.rows {
                        tr { "data-key": row.key.as_deref(),
                            th { scope: "row",
                                if let Some(img) = &row.head {
                                    FallbackImg {
                                        class: "arena-skill-icon".to_owned(),
                                        title: img.title.clone().unwrap_or_default(),
                                        primary: img.src.clone(),
                                    }
                                }
                                // The letter stands in while the ability icon is missing.
                                if let Some(key) = &row.key {
                                    span { class: "arena-skill-key", "{key}" }
                                }
                            }
                            for (cell , taken) in row.cells.iter().zip(row.taken.iter().copied()) {
                                if row.key.is_none() {
                                    th { scope: "col", "{cell}" }
                                } else {
                                    td { class: taken.then_some("on"), "{cell}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
