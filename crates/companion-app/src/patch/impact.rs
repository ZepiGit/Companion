use std::collections::BTreeMap;
use std::rc::Rc;

use companion_core::assets_url::Assets;
use companion_core::i18n::Lang;
use companion_core::patch::{ChampionChange, PatchBlock, PatchRelease};
use companion_core::patch_impact::{Buckets, PatchImpact, Sample};
use companion_core::profile_history::data::HistoryRow;
use companion_core::profile_history::row::{game_context, queue_label};
use companion_ipc::payloads::patch::PatchNotesPayload;
use dioxus::prelude::*;
use serde_json::Value;

use super::{icon_img, model, BlockView};
use crate::data::{builds, static_data::CatalogState};
use crate::i18n_ctx::tr;
use crate::state::AppState;

#[derive(Default)]
struct Saved {
    champions: BTreeMap<i64, Vec<String>>,
    items: BTreeMap<i64, Vec<String>>,
}

impl Saved {
    fn read(document: &Value, assets: &Assets) -> Self {
        let mut saved = Self::default();
        let scopes = document
            .get("default")
            .map(|scope| (None, scope))
            .into_iter()
            .chain(
                document
                    .get("perChamp")
                    .and_then(Value::as_object)
                    .into_iter()
                    .flatten()
                    .filter_map(|(id, scope)| {
                        Some((Some(id.parse::<i64>().ok().filter(|id| *id > 0)?), scope))
                    }),
            );
        for (champion, scope) in scopes {
            for build in scope
                .get("builds")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let Some(name) = build
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                else {
                    continue;
                };
                let Some(ids) = build.get("items").and_then(Value::as_array) else {
                    continue;
                };
                let off = build.get("off").and_then(Value::as_array);
                let mut used = false;
                let label = match champion.and_then(|id| assets.champ_by_id(id)) {
                    Some(champ) => format!("{} · {name}", champ.name),
                    None => name.to_owned(),
                };
                for (index, item) in ids.iter().enumerate() {
                    if off.is_some_and(|off| off.iter().any(|i| i.as_u64() == Some(index as u64))) {
                        continue;
                    }
                    let Some(id) = item
                        .as_i64()
                        .or_else(|| item.as_str()?.parse().ok())
                        .filter(|id| *id > 0)
                    else {
                        continue;
                    };
                    used = true;
                    let names = saved.items.entry(id).or_default();
                    if !names.contains(&label) {
                        names.push(label.clone());
                    }
                }
                if let Some(id) = champion.filter(|_| used) {
                    saved.champions.entry(id).or_default().push(name.to_owned());
                }
            }
        }
        saved
    }
}

fn champion_sections<'a>(
    release: &'a PatchRelease,
    assets: &Assets,
) -> BTreeMap<i64, Vec<&'a ChampionChange>> {
    let mut sections = BTreeMap::<i64, Vec<_>>::new();
    if let Some(champions) = &assets.champs {
        for change in &release.champion_changes {
            let mut matches = champions
                .iter()
                .filter(|(_, champ)| model::section_matches(champ, change));
            if let (Some((&id, _)), None) = (matches.next(), matches.next()) {
                sections.entry(id).or_default().push(change);
            }
        }
    }
    sections
}

struct ItemSection<'a> {
    id: i64,
    title: &'a str,
    blocks: &'a [PatchBlock],
}

fn item_sections<'a>(release: &'a PatchRelease, assets: &Assets) -> Vec<ItemSection<'a>> {
    let mut sections = Vec::new();
    let mut in_items = false;
    for (index, block) in release.blocks.iter().enumerate() {
        if let PatchBlock::Heading {
            level: 1..=2,
            anchor,
            ..
        } = block
        {
            in_items = anchor.as_deref() == Some("patch-items");
        }
        let PatchBlock::Heading {
            level: 3,
            text,
            item_id,
            ability_file: None,
            anchor,
        } = block
        else {
            continue;
        };
        let id = match item_id {
            Some(id) => model::item_icon(assets, *id).map(|_| *id),
            None if release
                .champion_changes
                .iter()
                .any(|change| change.anchor == *anchor && change.title == *text) =>
            {
                None
            }
            None if in_items => model::item_id(assets, text),
            None => None,
        };
        let Some(id) = id else { continue };
        let body = &release.blocks[index + 1..];
        let end = body
            .iter()
            .position(|block| matches!(block, PatchBlock::Heading { level: 1..=3, .. }))
            .unwrap_or(body.len());
        if body[..end].iter().any(PatchBlock::has_content) {
            sections.push(ItemSection {
                id,
                title: text,
                blocks: &body[..end],
            });
        }
    }
    sections
}

fn metric(value: Option<f64>, games: i64, percent: bool) -> String {
    match value {
        Some(value) if percent => format!("{:.1}% (n={games})", value * 100.0),
        Some(value) => format!("{value:.2} (n={games})"),
        None => format!("– (n={games})"),
    }
}

fn comparison(lang: Lang, display: &str, id: i64, buckets: &Buckets) -> Element {
    let t = |key: &str| tr(lang, key).into_owned();
    let row = HistoryRow {
        queue_id: Some(id).into(),
        ..Default::default()
    };
    let label = queue_label(&row, &game_context(Some(id), None, None), &t);
    let sample = |label: String, sample: &Sample| {
        rsx! {
            tr {
                th { scope: "row", "{label}" }
                td { "{sample.games}" }
                td { {metric(sample.win_rate, sample.result_games, true)} }
                td { {metric(sample.kda, sample.kda_games, false)} }
            }
        }
    };
    rsx! {
        table { class: "patch-comparison",
            caption { "{label} · #{id}" }
            thead { tr {
                th { scope: "col", {t("patch.impact.on")} }
                th { scope: "col", {t("patch.top.games")} }
                th { scope: "col", {t("trends.winRate")} }
                th { scope: "col", {t("profile.kda")} }
            } }
            tbody {
                {sample(t("patch.impact.before"), &buckets.before)}
                {sample(display.to_owned(), &buckets.on_patch)}
                if buckets.delta.win_rate.is_some() || buckets.delta.kda.is_some() {
                    tr { class: "patch-delta",
                        th { scope: "row", {t("patch.impact.delta")} }
                        td { "–" }
                        td { {buckets.delta.win_rate.map_or_else(|| "–".into(), |v| format!("{:+.1} {}", v * 100.0, t("patch.impact.points")))} }
                        td { {buckets.delta.kda.map_or_else(|| "–".into(), |v| format!("{v:+.2}"))} }
                    }
                }
            }
        }
    }
}

fn champion_card(
    assets: &Assets,
    lang: Lang,
    id: i64,
    games: Option<i64>,
    names: Option<&Vec<String>>,
    changes: &[&ChampionChange],
) -> Element {
    let Some(champ) = assets.champ_by_id(id) else {
        return rsx! {};
    };
    rsx! {
        article { class: "patch-top-card",
            h5 { class: "patch-champ-name",
                if let Some(url) = assets.champ_icon_url(id) {
                    {icon_img(url, "patch-icon patch-icon--champion")}
                }
                "{champ.name}"
                if let Some(games) = games {
                    span { class: "patch-muted", {tr(lang, "profile.games").replace("{n}", &games.to_string())} }
                }
            }
            if let Some(names) = names {
                p { class: "patch-muted", {tr(lang, "patch.impact.saved").into_owned()} ": " {names.join(", ")} }
            }
            for change in changes {
                div { class: "patch-change",
                    h6 { class: "patch-change-title", "{change.title}" }
                    for block in &change.blocks {
                        BlockView { block: block.clone(), icon: model::ability_icon_for_block(assets, Some(champ), block) }
                    }
                }
            }
        }
    }
}

#[component]
pub(super) fn PatchPersonal(
    payload: Rc<PatchNotesPayload>,
    history: Signal<CatalogState<Rc<PatchImpact>>>,
    lang: Lang,
    on_retry: EventHandler<MouseEvent>,
) -> Element {
    let state = use_context::<AppState>();
    let t = |key: &str| tr(lang, key).into_owned();
    let Some(release) = payload.release.as_ref() else {
        return rsx! {};
    };
    let assets = state.data.static_data.read_assets();
    let catalogs = state.data.static_data.state.read();
    let history = history.read();
    let impact = match &*history {
        CatalogState::Ready(impact) => Some(impact.as_ref()),
        _ => None,
    };
    let saved = Saved::read(&builds::current(&state), &assets);
    let changes = champion_sections(release, &assets);
    let has_catalog = assets.champs.as_ref().is_some_and(|rows| !rows.is_empty());
    let have_games = impact.is_some_and(|data| data.window_games > 0);
    let catalog_needed = have_games || !saved.champions.is_empty();
    let error = match &*history {
        CatalogState::Error(message) => Some(message.as_str()),
        _ if catalog_needed && !has_catalog && !matches!(catalogs.meta, CatalogState::Loading) => {
            Some("patch.top.catalogError")
        }
        _ => None,
    };
    let mut opponents: Vec<_> = impact
        .into_iter()
        .flat_map(|data| &data.opponents)
        .filter(|(id, evidence)| evidence.known_for_patch() >= 2 && changes.contains_key(*id))
        .collect();
    opponents.sort_by_key(|(_, evidence)| std::cmp::Reverse(evidence.known_for_patch()));
    let saved_hits: Vec<_> = saved
        .champions
        .iter()
        .filter(|(id, _)| changes.contains_key(*id))
        .collect();
    let item_hits: Vec<_> = item_sections(release, &assets)
        .into_iter()
        .filter(|section| {
            saved.items.contains_key(&section.id)
                || impact.is_some_and(|data| {
                    data.items
                        .get(&section.id)
                        .is_some_and(|e| e.known_for_patch() > 0)
                })
        })
        .collect();
    rsx! {
        section { class: "patch-top patch-impact", aria_label: t("patch.impact.title"),
            h3 { class: "patch-section-title", {t("patch.impact.title")} }
            if let Some(message) = error {
                div { class: "state-card state-card--error", role: "alert",
                    p { {t(message)} }
                    button { class: "chip", onclick: move |event| on_retry.call(event), {t("patch.action.retry")} }
                }
            } else if impact.is_none() || (catalog_needed && !has_catalog) {
                p { class: "patch-muted", role: "status", {t("patch.top.loading")} }
            } else if !have_games {
                p { class: "patch-muted", {t("patch.top.empty")} }
            }
            if let Some(data) = impact.filter(|_| have_games) {
                section { class: "patch-results",
                    h4 { {t("patch.impact.compare")} }
                    p { class: "patch-muted", {t("patch.impact.context")} }
                    if data.overall.unknown.games > 0 {
                        p { class: "patch-muted", {t("patch.impact.unknown")} ": {data.overall.unknown.games}" }
                    }
                    if data.queues.values().all(|b| b.before.games + b.on_patch.games == 0) {
                        p { class: "patch-muted", {t("patch.impact.noQueue")} }
                    }
                    div { class: "patch-queue-grid",
                        for (&id, buckets) in &data.queues {
                            if buckets.before.games + buckets.on_patch.games > 0 {
                                {comparison(lang, &release.display, id, buckets)}
                            }
                        }
                    }
                }
                if has_catalog {
                    section { class: "patch-own",
                        h4 { {t("patch.impact.own")} }
                        if !data.champions.iter().any(|c| changes.contains_key(&c.champion_id)) {
                            p { class: "patch-muted", {t("patch.top.noChanges")} }
                        }
                        for entry in &data.champions {
                            if let Some(sections) = changes.get(&entry.champion_id) {
                                {champion_card(&assets, lang, entry.champion_id, Some(entry.buckets.games()), None, sections)}
                            }
                        }
                    }
                    section { class: "patch-opponents",
                        h4 { {t("patch.impact.opponents")} }
                        if opponents.is_empty() {
                            p { class: "patch-muted", {t("patch.impact.noOpponents")} }
                        }
                        for (id, evidence) in opponents {
                            {champion_card(&assets, lang, *id, Some(evidence.known_for_patch()), None, &changes[id])}
                        }
                    }
                }
            }
            section { class: "patch-builds",
                h4 { {t("patch.impact.builds")} }
                for (id, names) in &saved_hits {
                    if impact.is_some_and(|data| data.champion(**id).is_some()) {
                        p { class: "patch-muted",
                            if let Some(champ) = assets.champ_by_id(**id) {
                                strong { "{champ.name} · " }
                            }
                            {t("patch.impact.saved")} ": " {names.join(", ")}
                        }
                    } else {
                        {champion_card(&assets, lang, **id, None, Some(names), &changes[*id])}
                    }
                }
                match &catalogs.items {
                    CatalogState::Loading => rsx! { p { class: "patch-muted", role: "status", {t("patch.impact.loadingItems")} } },
                    CatalogState::Error(_) => rsx! { p { class: "patch-muted", role: "status", {t("patch.impact.itemError")} } },
                    CatalogState::Ready(_) => rsx! {
                        if item_hits.is_empty() && saved_hits.is_empty() && impact.is_some() && (!catalog_needed || has_catalog) {
                            p { class: "patch-muted", {t("patch.impact.noBuilds")} }
                        }
                        for hit in &item_hits {
                            article { class: "patch-item-change",
                                h5 { class: "patch-champ-name",
                                    if let Some(url) = model::item_icon(&assets, hit.id) {
                                        {icon_img(url, "patch-icon patch-icon--ability")}
                                    }
                                    "{hit.title}"
                                }
                                if let Some(names) = saved.items.get(&hit.id) {
                                    p { class: "patch-muted", {t("patch.impact.saved")} ": " {names.join(", ")} }
                                }
                                if let Some(games) = impact.and_then(|data| data.items.get(&hit.id).map(|e| e.known_for_patch())).filter(|games| *games > 0) {
                                    p { class: "patch-muted", {t("patch.impact.used")} ": " {games.to_string()} }
                                }
                                for block in hit.blocks {
                                    BlockView { block: block.clone(), icon: None }
                                }
                            }
                        }
                    },
                }
            }
        }
    }
}
