//! Golden test for the `rec_model` module: every case of
//! `tests/golden/rec_model.json` (recorded from the running ui/main.js and
//! ui/probuilds.js in jsdom, see `tools/oracle/cases/rec_model.mjs`) must be
//! reproduced by the Rust port. The page of each case is rebuilt from the
//! same inputs — the recorded catalog, the preview item fixture, the storage
//! seeds — and the views are projected onto the DOM projection the oracle
//! recorded.

mod common;

use std::collections::BTreeMap;

use common::{assert_json_close, load_golden, GoldenCase};
use companion_core::assets_url::{parse_item_db, Assets, ChampionAsset, StaticMeta};
use companion_core::build::BuildData;
use companion_core::builds_model::apply;
use companion_core::i18n::{t, Lang};
use companion_core::items::ItemDb;
use companion_core::rec_model::{
    adopt_build, auto_import, browse_context, compatible_recommendation, element_key, element_on,
    legacy_element_writes, recommendation_matches, runes_import_log, spells_import_log, AfterItems,
    AfterMeta, AfterRec, BodyText, BrowseContext, CardView, DetailPage, EmptyBox, HostView,
    IconPart, Img, MatchupSide, OptionRow, PageInputs, PrioItem, ProArea, RecView, RuneColumn,
    RunePageView, SkillsView, Stat, ELEMENTS,
};
use companion_core::shell::{normalize_mode, Mode};
use serde_json::{json, Value};

const VERSION: &str = "16.18.1";
const EMPTY_DOCUMENT: &str =
    r#"{"default":{"builds":[{"name":"Standard","items":[],"off":[]}],"active":0},"perChamp":{}}"#;

fn golden() -> Vec<GoldenCase> {
    load_golden("rec_model")
}

fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/items-preview-16.18.1.json"))
        .expect("the preview item fixture parses")
}

/// The catalog the oracle page holds: the recorded `catalog` case.
struct Catalog {
    assets: Assets,
    compact: Assets,
    db: ItemDb,
}

fn catalog(cases: &[GoldenCase]) -> Catalog {
    let recorded = &cases
        .iter()
        .find(|case| case.id == "catalog")
        .expect("the golden file records the catalog")
        .result;
    let meta = StaticMeta::from_value(recorded).expect("the recorded catalog parses");
    let slugs: BTreeMap<i64, String> = meta
        .champions
        .iter()
        .map(|(id, champ)| (*id, champ.slug.clone()))
        .collect();
    let fixture = fixture();
    let db = ItemDb::from_data_dragon(
        &fixture["dataDragon"],
        Some(&fixture["evidence"]),
        VERSION,
        "en_US",
    )
    .expect("the fixture normalizes")
    .with_versions(Some(VERSION.to_owned()), Some(VERSION.to_owned()))
    .with_meta_version(Some(VERSION.to_owned()))
    .with_champion_slugs(slugs);
    let rows: serde_json::Map<String, Value> = db
        .items()
        .iter()
        .map(|(id, item)| {
            (
                id.to_string(),
                serde_json::to_value(item).expect("an item serializes"),
            )
        })
        .collect();
    let items = parse_item_db(&Value::Object(rows)).expect("the item rows parse");
    let mut assets = Assets::from_catalogs(Some(items), Some(meta));
    assets.item_version = Some(VERSION.to_owned());
    let mut compact = assets.clone();
    compact.rune_trees = None;
    Catalog {
        assets,
        compact,
        db,
    }
}

/// The page state of a spec: storage, language, mode, lane scope, champion.
struct Page {
    store: BTreeMap<String, String>,
    lang: Lang,
    mode: Mode,
    rec_pos: String,
    input: String,
    editing: bool,
    compact: bool,
    item_version: String,
    detail: DetailPage<Value>,
}

impl Page {
    fn new(spec: &Value) -> Self {
        let mut store: BTreeMap<String, String> = spec["store"]
            .as_object()
            .map(|store| {
                store
                    .iter()
                    .map(|(key, value)| {
                        (key.clone(), value.as_str().unwrap_or_default().to_owned())
                    })
                    .collect()
            })
            .unwrap_or_default();
        // The migration of the dropped items switch runs when the page loads.
        for key in legacy_element_writes(|key| store.get(key).cloned()) {
            store.insert(key, "0".to_owned());
        }
        let lang = spec["lang"]
            .as_str()
            .and_then(Lang::from_code)
            .unwrap_or(Lang::En);
        let mut detail = DetailPage::new(lang);
        detail.champion = spec["champion"].as_i64();
        Self {
            store,
            lang,
            mode: normalize_mode(spec["mode"].as_str()),
            rec_pos: spec["recPos"].as_str().unwrap_or("AUTO").to_owned(),
            input: String::new(),
            editing: false,
            compact: spec["catalog"].as_str() == Some("compact"),
            item_version: VERSION.to_owned(),
            detail,
        }
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.store.get(key).map(String::as_str)
    }

    fn tier(&self) -> String {
        companion_core::champs_model::rec_tier(self.get("recTier_v1"))
    }

    fn region(&self) -> String {
        companion_core::champs_model::rec_region(self.get("recRegion_v1"))
    }

    fn context(&self) -> BrowseContext {
        browse_context(
            self.detail.champion,
            self.mode,
            &self.rec_pos,
            &self.region(),
            &self.tier(),
            Some(&self.item_version),
        )
    }

    fn assets<'a>(&self, catalog: &'a Catalog) -> &'a Assets {
        if self.compact {
            &catalog.compact
        } else {
            &catalog.assets
        }
    }

    fn with_inputs<R>(
        &mut self,
        catalog: &Catalog,
        run: impl FnOnce(&mut DetailPage<Value>, &PageInputs<'_>) -> R,
    ) -> R {
        let store = self.store.clone();
        let on = move |elem: &str| element_on(store.get(&element_key(elem)).map(String::as_str));
        let tier = self.tier();
        let rec_pos = self.rec_pos.clone();
        let input = self.input.clone();
        let assets = self.assets(catalog);
        let inputs = PageInputs {
            assets,
            db: &catalog.db,
            lang: self.lang,
            mode: self.mode,
            rec_pos: &rec_pos,
            rec_tier: &tier,
            input: &input,
            on: &on,
        };
        run(&mut self.detail, &inputs)
    }

    fn champ(&self, catalog: &Catalog) -> Option<ChampionAsset> {
        let id = self.detail.champion?;
        self.assets(catalog).champs.as_ref()?.get(&id).cloned()
    }
}

// Projections.

fn img(img: &Img) -> Value {
    json!({ "src": img.src, "title": img.title, "cls": img.cls })
}

fn card(card: &CardView, lang: Lang) -> Value {
    let body = card.body.as_ref().map(|body| match body {
        BodyText::Key(key) => json!({ "tag": "p", "key": key, "text": t(key, lang) }),
        BodyText::Frozen { tag, text } => json!({ "tag": tag, "key": null, "text": text }),
    });
    json!({
        "kind": card.kind,
        "role": card.role(),
        "title": card.title_key,
        "titleText": t(card.title_key, lang),
        "body": body,
        "action": card.action_key.map(|key| json!({ "key": key, "text": t(key, lang) })),
        "diagnostic": card.diagnostic.as_ref().map(|d| json!({ "summary": d.summary, "text": d.text })),
    })
}

fn icons(parts: &[IconPart]) -> Value {
    Value::Array(
        parts
            .iter()
            .map(|part| match part {
                IconPart::Arrow => json!({ "kind": "arrow", "text": "\u{2192}" }),
                IconPart::Img(image) => {
                    let mut value = img(image);
                    value["kind"] = json!("img");
                    value
                }
                IconPart::Label { text, sr_only } => json!({
                    "kind": "label",
                    "cls": if *sr_only { "item-acquisition sr-only" } else { "item-acquisition" },
                    "text": text,
                }),
            })
            .collect(),
    )
}

fn stat(stat: Option<&Stat>) -> Value {
    match stat {
        None => Value::Null,
        Some(stat) => json!({
            "text": stat.text(),
            "strong": if stat.rich { stat.wr.clone() } else { None },
        }),
    }
}

fn option_rows(rows: &[OptionRow]) -> Value {
    Value::Array(
        rows.iter()
            .map(|row| json!({ "icons": icons(&row.icons), "stat": stat(row.stat.as_ref()) }))
            .collect(),
    )
}

fn host_card<T>(host: &HostView<T>, lang: Lang) -> Value {
    match host {
        HostView::Card(view) => card(view, lang),
        _ => Value::Null,
    }
}

fn data_state(detail: &DetailPage<Value>, slot: usize) -> Value {
    json!(detail.sticky.data_state[slot])
}

fn project_options(
    host: &HostView<Vec<OptionRow>>,
    detail: &DetailPage<Value>,
    slot: usize,
    lang: Lang,
) -> Value {
    json!({
        "card": host_card(host, lang),
        "dataState": data_state(detail, slot),
        "rows": match host { HostView::Content(rows) => option_rows(rows), _ => json!([]) },
    })
}

fn project_completed(view: Option<&RecView>, detail: &DetailPage<Value>, lang: Lang) -> Value {
    let Some(view) = view else {
        return json!({ "card": null, "dataState": data_state(detail, 2), "rows": [], "tiers": null });
    };
    let (rows, tiers) = match &view.completed {
        HostView::Content(completed) => (option_rows(&completed.rows), completed.tiers.as_ref()),
        _ => (json!([]), None),
    };
    json!({
        "card": host_card(&view.completed, lang),
        "dataState": data_state(detail, 2),
        "rows": rows,
        "tiers": tiers.map(|tiers| json!({
            "heading": tiers.heading,
            "hint": tiers.hint,
            "tabindex": "0",
            "role": "region",
            "aria": tiers.aria,
            "groups": tiers.groups.iter().map(|group| json!({
                "badge": { "cls": format!("tier-badge t-{}", group.tier), "text": group.badge },
                "label": group.label,
                "count": group.count.to_string(),
                "items": group.items.iter().map(|item| json!({
                    "title": item.title,
                    "aria": item.title,
                    "tabindex": "0",
                    "role": "group",
                    "icons": icons(&item.icons),
                })).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        })),
    })
}

fn project_variants(view: Option<&RecView>, detail: &DetailPage<Value>, lang: Lang) -> Value {
    let cards = match view.map(|view| (&view.variants, view.selected)) {
        Some((HostView::Content(variants), selected)) => variants
            .cards
            .iter()
            .enumerate()
            .map(|(index, card)| {
                json!({
                    "tag": "button",
                    "type": "button",
                    "primary": index == selected,
                    "pressed": if index == selected { "true" } else { "false" },
                    "name": card.name,
                    "stat": stat(card.stat.as_ref()),
                    "icons": icons(&card.icons),
                })
            })
            .collect(),
        _ => Vec::new(),
    };
    json!({
        "card": view.map_or(Value::Null, |view| host_card(&view.variants, lang)),
        "dataState": data_state(detail, 0),
        "selectedCore": detail.sticky.selected_core,
        "cards": cards,
    })
}

fn project_spells(view: Option<&RecView>, detail: &DetailPage<Value>, lang: Lang) -> Value {
    let rows = match view.map(|view| &view.spells) {
        Some(HostView::Content(rows)) => rows
            .iter()
            .map(|row| {
                json!({
                    "cls": "spell-row loadout-spells",
                    "icons": row.icons.iter().map(img).collect::<Vec<_>>(),
                    "label": row.label,
                    "wr": row.wr,
                    "games": row.games,
                })
            })
            .collect(),
        _ => Vec::new(),
    };
    json!({
        "rowsClass": detail.sticky.spell_rows,
        "card": view.map_or(Value::Null, |view| host_card(&view.spells, lang)),
        "dataState": data_state(detail, 3),
        "rows": rows,
    })
}

fn project_skills(view: Option<&RecView>, detail: &DetailPage<Value>, lang: Lang) -> Value {
    let skills: Option<&SkillsView> = match view.map(|view| &view.skills) {
        Some(HostView::Content(skills)) => Some(skills),
        _ => None,
    };
    let lower = |key: &str| key.to_lowercase();
    json!({
        "card": view.map_or(Value::Null, |view| host_card(&view.skills, lang)),
        "dataState": data_state(detail, 4),
        "head": skills.map(|skills| json!({
            "chip": skills.head.chip.as_ref().map(|(wr, games)| json!({ "wr": wr, "games": games })),
            "expl": skills.head.expl,
        })),
        "prio": skills.map(|skills| json!({
            "aria": skills.prio_aria,
            "items": skills.prio.iter().map(|item| match item {
                PrioItem::Sep => json!({ "kind": "sep", "text": "\u{203a}", "hidden": "true" }),
                PrioItem::Icon { key, img: image } => json!({
                    "kind": "icon", "cls": format!("abil-k abil-{}", lower(key)), "img": img(image), "badge": key,
                }),
                PrioItem::Key { key } => json!({ "kind": "key", "cls": format!("skill-key sk-{key}"), "text": key }),
            }).collect::<Vec<_>>(),
        })),
        "grid": skills.map(|skills| json!({
            "role": "img",
            "aria": skills.grid_aria,
            "rows": skills.rows.iter().map(|row| {
                let head = match (&row.head, &row.key) {
                    (Some(image), Some(key)) => {
                        let mut value = img(image);
                        value["kind"] = json!("img");
                        value["border"] = json!(format!("var(--sk-{})", lower(key)));
                        value
                    }
                    (Some(image), None) => {
                        let mut value = img(image);
                        value["kind"] = json!("img");
                        value["border"] = Value::Null;
                        value
                    }
                    (None, Some(key)) => json!({ "kind": "span", "cls": format!("g-head-fallback rsk-{key}"), "text": key }),
                    (None, None) => json!({ "kind": "span", "cls": "g-head", "text": "" }),
                };
                let cells: Vec<Value> = row.cells.iter().zip(&row.taken).map(|(text, taken)| match &row.key {
                    None => json!({ "cls": "loadout-skill-lv", "text": text }),
                    Some(key) => json!({
                        "cls": if *taken { format!("rsm-cell on rsk-{key}") } else { "rsm-cell".to_owned() },
                        "text": text,
                    }),
                }).collect();
                json!({ "head": head, "cells": cells })
            }).collect::<Vec<_>>(),
        })),
    })
}

fn project_column(column: &RuneColumn) -> Value {
    match column {
        RuneColumn::Board(board) => json!({
            "kind": "board",
            "cls": if board.primary { "rune-board primary" } else { "rune-board secondary" },
            "tint": board.tint,
            "paths": board.paths.iter().map(img).collect::<Vec<_>>(),
            "name": board.name,
            "slots": board.slots.iter().map(|slot| json!({
                "cls": if slot.keystone { "rune-slot keystone" } else { "rune-slot" },
                "options": slot.options.iter().map(|option| json!({
                    "cls": if option.selected { "rune-option is-selected" } else { "rune-option" },
                    "img": img(&option.img),
                    "mark": if option.selected { json!({ "text": "\u{2713}", "hidden": "true" }) } else { Value::Null },
                })).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        }),
        RuneColumn::Compact {
            primary,
            keystone,
            row,
        } => json!({
            "kind": "compact",
            "cls": if *primary { "rune-tree primary" } else { "rune-tree secondary" },
            "keystone": keystone.as_ref().map(img),
            "row": row.iter().map(img).collect::<Vec<_>>(),
        }),
        RuneColumn::Stack { children } => json!({
            "kind": "stack",
            "children": children.iter().map(project_column).collect::<Vec<_>>(),
        }),
        RuneColumn::Shards { rows } => json!({
            "kind": "shards",
            "rows": rows.iter().map(|row| row.iter().map(|option| json!({
                "cls": if option.selected { "rune-shard-option is-selected" } else { "rune-shard-option" },
                "img": option.img.as_ref().map(img),
                "dot": option.dot.as_ref().map(|text| json!({
                    "cls": if option.selected { "shard-dot on" } else { "shard-dot" }, "text": text,
                })),
                "mark": option.selected,
            })).collect::<Vec<_>>()).collect::<Vec<_>>(),
        }),
    }
}

fn project_page_view(page: &RunePageView) -> Value {
    json!({
        "cls": "rune-page blitz",
        "hidden": false,
        "columns": page.columns.iter().map(project_column).collect::<Vec<_>>(),
    })
}

fn project_runes(view: Option<&RecView>) -> Value {
    let Some(runes) = view.map(|view| &view.runes) else {
        return json!({ "tabs": null, "pages": [] });
    };
    json!({
        "tabs": runes.tabs.as_ref().map(|tabs| json!({
            "inHead": true,
            "items": tabs.iter().enumerate().map(|(index, tab)| json!({
                "cls": if index == runes.shown { "loadout-keychip active" } else { "loadout-keychip" },
                "type": "button",
                "pressed": if index == runes.shown { "true" } else { "false" },
                "icon": tab.icon.as_ref().map(img),
                "wr": tab.wr,
                "games": tab.games,
            })).collect::<Vec<_>>(),
        })),
        "pages": runes.page.iter().map(project_page_view).collect::<Vec<_>>(),
    })
}

fn project_empty(detail: &DetailPage<Value>, lang: Lang) -> Value {
    match &detail.empty {
        EmptyBox::Hero(drawn) => json!({
            "hidden": detail.empty_hidden,
            "hero": { "title": t("rec.emptyTitle", *drawn), "text": t("rec.empty", *drawn) },
            "card": null,
            "diagnostics": [],
        }),
        EmptyBox::Card {
            card: view,
            diagnostics,
        } => json!({
            "hidden": detail.empty_hidden,
            "hero": null,
            "card": card(view, lang),
            "diagnostics": diagnostics.iter().map(|d| json!({ "summary": d.summary, "text": d.text })).collect::<Vec<_>>(),
        }),
    }
}

fn project_visibility(detail: &DetailPage<Value>, lang: Lang) -> Value {
    let sections: serde_json::Map<String, Value> = ELEMENTS
        .iter()
        .enumerate()
        .map(|(index, elem)| ((*elem).to_owned(), json!([detail.applied.hidden[index]])))
        .collect();
    json!({
        "sections": sections,
        "runesView": {
            "key": detail.applied.runes_view_key,
            "text": t(detail.applied.runes_view_key, lang),
            "controls": detail.applied.runes_view_controls,
        },
        "matchupsViewHidden": detail.applied.matchups_view_hidden,
    })
}

fn project_page(detail: &DetailPage<Value>, lang: Lang) -> Value {
    let view = detail.view.as_ref();
    json!({
        "empty": project_empty(detail, lang),
        "contentHidden": detail.content_hidden,
        "head": {
            "hidden": detail.head.hidden,
            "icon": detail.head.icon,
            "name": detail.head.name,
            "context": detail.head.context,
        },
        "meta": {
            "text": detail.meta.text,
            "provenance": detail.meta.provenance.as_ref().map(|p| json!({
                "summary": p.summary,
                "rows": p.rows.iter().flat_map(|(dt, dd)| [json!({ "tag": "dt", "text": dt }), json!({ "tag": "dd", "text": dd })]).collect::<Vec<_>>(),
            })),
        },
        "visibility": project_visibility(detail, lang),
        "adoptHidden": view.is_none_or(|view| view.adopt_hidden),
        "saveHidden": view.is_none_or(|view| view.save_hidden),
        "runes": project_runes(view),
        "spells": project_spells(view, detail, lang),
        "skills": project_skills(view, detail, lang),
        "variants": project_variants(view, detail, lang),
        "starter": match view {
            Some(view) => project_options(&view.starter, detail, 1, lang),
            None => json!({ "card": null, "dataState": data_state(detail, 1), "rows": [] }),
        },
        "completed": project_completed(view, detail, lang),
    })
}

fn project_side(side: Option<&MatchupSide>) -> Value {
    match side {
        None => json!({ "colHidden": false, "rows": [], "listed": false }),
        Some(side) => json!({
            "colHidden": side.col_hidden,
            "rows": side.rows.iter().map(|row| json!({
                "img": img(&row.img), "name": row.name, "games": row.games, "wr": row.wr,
            })).collect::<Vec<_>>(),
            "listed": true,
        }),
    }
}

fn project_matchups(detail: &DetailPage<Value>) -> Value {
    let view = detail.matchups.as_ref();
    let matchups = ELEMENTS
        .iter()
        .position(|elem| *elem == "matchups")
        .expect("the matchups section is one of the elements");
    json!({
        "sectionHidden": detail.applied.hidden[matchups],
        "meta": view.map_or("", |view| view.meta.as_str()),
        "favored": project_side(view.map(|view| &view.favored)),
        "counters": project_side(view.map(|view| &view.counters)),
        "haveData": detail.matchups_have_data,
    })
}

fn project_pro(detail: &DetailPage<Value>, lang: Lang) -> Value {
    let toggle = detail.pro_toggle;
    let expanded = toggle.is_some_and(|toggle| toggle.expanded);
    let (card_value, rows, empty) = match &detail.pro {
        ProArea::Empty => (Value::Null, Vec::new(), Value::Null),
        ProArea::Card(view) => (card(view, lang), Vec::new(), Value::Null),
        ProArea::Ready {
            response,
            lang: drawn,
            ..
        } => {
            let matches = response["matches"].as_array().cloned().unwrap_or_default();
            let rows: Vec<Value> = matches
                .iter()
                .enumerate()
                .map(|(index, m)| {
                    json!({
                        "hidden": toggle.is_some_and(|toggle| toggle.row_hidden(index)),
                        "name": m["name"].as_str().unwrap_or_default(),
                    })
                })
                .collect();
            let empty = if matches.is_empty() {
                json!(t("builds.proEmpty", *drawn))
            } else {
                Value::Null
            };
            (Value::Null, rows, empty)
        }
    };
    json!({
        "card": card_value,
        "expanded": expanded,
        "rows": rows,
        "empty": empty,
        "toggle": {
            "hidden": toggle.is_none_or(|toggle| toggle.hidden()),
            "expanded": if expanded { "true" } else { "false" },
            "labels": [expanded, !expanded],
        },
    })
}

// The render cases.

fn champ_or_unknown(page: &Page, catalog: &Catalog) -> ChampionAsset {
    page.champ(catalog).unwrap_or_else(|| ChampionAsset {
        slug: "Unknown".to_owned(),
        name: "Unknown".to_owned(),
        title: String::new(),
        abilities: BTreeMap::new(),
    })
}

fn set_element(page: &mut Page, elem: &str, on: bool) {
    page.store
        .insert(element_key(elem), if on { "1" } else { "0" }.to_owned());
}

fn run_render(spec: &Value, catalog: &Catalog) -> Value {
    let mut page = Page::new(spec);
    let mut out = Vec::new();
    let rec = spec["rec"].clone();
    page.detail.last_rec = Some(rec.clone());
    let champ = champ_or_unknown(&page, catalog);
    page.with_inputs(catalog, |detail, inputs| {
        detail.render(rec.clone(), Some(&champ), inputs)
    });
    out.push(json!({ "step": "render", "page": project_page(&page.detail, page.lang) }));
    for (index, step) in spec["steps"].as_array().into_iter().flatten().enumerate() {
        let op = step["op"].as_str().expect("a step names its op");
        match op {
            "variant" => {
                let index = step["index"].as_u64().expect("an index") as usize;
                let detail = &mut page.detail;
                if let Some(view) = detail.view.as_mut() {
                    view.select(&mut detail.sticky, index);
                }
            }
            "runeTab" => {
                let index = step["index"].as_u64().expect("an index") as usize;
                let assets = page.assets(catalog).clone();
                if let Some(view) = page.detail.view.as_mut() {
                    view.runes.show(&assets, index);
                }
            }
            "render" => {
                let rec = step["rec"].clone();
                page.detail.last_rec = Some(rec.clone());
                let champ = champ_or_unknown(&page, catalog);
                page.with_inputs(catalog, |detail, inputs| {
                    detail.render(rec, Some(&champ), inputs)
                });
            }
            "lang" => {
                page.lang = Lang::from_code(step["lang"].as_str().expect("a language"))
                    .expect("a known language");
                page.with_inputs(catalog, |detail, inputs| detail.language_changed(inputs));
            }
            "mode" => {
                page.mode = normalize_mode(step["mode"].as_str());
                page.rec_pos = step["recPos"].as_str().unwrap_or("AUTO").to_owned();
                page.with_inputs(catalog, |detail, inputs| {
                    detail.apply_visibility(inputs.mode, inputs.rec_pos, inputs.on)
                });
            }
            "toggle" => {
                set_element(
                    &mut page,
                    step["elem"].as_str().expect("an element"),
                    step["on"].as_bool().expect("a state"),
                );
                page.with_inputs(catalog, |detail, inputs| {
                    detail.apply_visibility(inputs.mode, inputs.rec_pos, inputs.on)
                });
            }
            "edit" => page.editing = !page.editing,
            "hide" => {
                if page.editing {
                    set_element(&mut page, step["elem"].as_str().expect("an element"), false);
                    page.with_inputs(catalog, |detail, inputs| {
                        detail.apply_visibility(inputs.mode, inputs.rec_pos, inputs.on)
                    });
                }
            }
            other => panic!("unknown render step {other}"),
        }
        out.push(json!({ "step": format!("{index}:{op}"), "page": project_page(&page.detail, page.lang) }));
    }
    Value::Array(out)
}

fn run_head(spec: &Value, catalog: &Catalog) -> Value {
    let mut page = Page::new(spec);
    page.input = spec["input"].as_str().unwrap_or_default().to_owned();
    let rec = spec.get("rec").filter(|rec| !rec.is_null()).cloned();
    page.with_inputs(catalog, |detail, inputs| {
        detail.update_head(rec.as_ref(), inputs)
    });
    json!({
        "hidden": page.detail.head.hidden,
        "icon": page.detail.head.icon,
        "name": page.detail.head.name,
        "context": page.detail.head.context,
    })
}

fn run_synergies(spec: &Value, catalog: &Catalog) -> Value {
    let mut page = Page::new(spec);
    page.detail.last_rec = spec.get("lastRec").filter(|rec| !rec.is_null()).cloned();
    let syn = spec["syn"].clone();
    page.with_inputs(catalog, |detail, inputs| {
        detail.render_synergies(syn, inputs)
    });
    let mut out = vec![project_matchups(&page.detail)];
    for step in spec["steps"].as_array().into_iter().flatten() {
        match step["op"].as_str() {
            Some("lang") => {
                page.lang =
                    Lang::from_code(step["lang"].as_str().expect("a language")).expect("known");
                page.with_inputs(catalog, |detail, inputs| detail.language_changed(inputs));
            }
            Some("toggle") => {
                set_element(
                    &mut page,
                    "matchups",
                    step["on"].as_bool().expect("a state"),
                );
                page.with_inputs(catalog, |detail, inputs| {
                    detail.apply_visibility(inputs.mode, inputs.rec_pos, inputs.on)
                });
            }
            other => panic!("unknown synergy step {other:?}"),
        }
        out.push(project_matchups(&page.detail));
    }
    Value::Array(out)
}

fn render_pro(page: &mut Page, pb: &Value) {
    let rows = pb["matches"].as_array().map_or(0, Vec::len);
    let lang = page.lang;
    let detail = &mut page.detail;
    detail.pro = ProArea::Ready {
        response: pb.clone(),
        rendered_at_ms: 0,
        lang,
    };
    detail.pro_toggle = Some(companion_core::rec_model::ProToggle {
        rows,
        expanded: false,
    });
}

fn run_pro(spec: &Value) -> Value {
    let mut page = Page::new(spec);
    render_pro(&mut page, &spec["pb"]);
    let mut out = vec![project_pro(&page.detail, page.lang)];
    for step in spec["steps"].as_array().into_iter().flatten() {
        match step["op"].as_str() {
            Some("toggle") => page.detail.toggle_pro(),
            Some("render") => render_pro(&mut page, &step["pb"]),
            other => panic!("unknown pro step {other:?}"),
        }
        out.push(project_pro(&page.detail, page.lang));
    }
    Value::Array(out)
}

fn run_import(spec: &Value, catalog: &Catalog) -> Value {
    let page = Page::new(spec);
    let rec = spec.get("rec").filter(|rec| !rec.is_null());
    let champ = spec.get("champ").filter(|champ| !champ.is_null());
    let name = champ.map(|champ| champ["name"].as_str().unwrap_or("undefined").to_owned());
    let plan = auto_import(
        rec,
        name.as_deref(),
        page.assets(catalog),
        page.mode,
        &page.rec_pos,
    );
    let mut invokes = Vec::new();
    let mut log: Vec<String> = Vec::new();
    if let Some(line) = plan.log {
        log.push(line.to_owned());
    }
    if let Some(runes) = &plan.runes {
        invokes.push(("import_runes", runes.args()));
    }
    if let Some(spells) = &plan.spells {
        invokes.push(("import_spells", spells.args()));
    }
    for answer in spec["answers"].as_array().into_iter().flatten() {
        let index = answer["call"].as_u64().expect("a call") as usize;
        let result = match answer.get("err") {
            Some(error) => Err(error.as_str().unwrap_or_default().to_owned()),
            None => Ok(Value::Null),
        };
        log.push(match invokes[index].0 {
            "import_runes" => runes_import_log(&result),
            _ => spells_import_log(&result),
        });
    }
    json!({
        "invokes": invokes.iter().map(|(command, args)| json!({ "command": command, "args": args })).collect::<Vec<_>>(),
        "log": log,
    })
}

fn run_adopt(spec: &Value, catalog: &Catalog) -> Value {
    let page = Page::new(spec);
    let assets = page.assets(catalog);
    let known = |id: i64| {
        assets
            .champs
            .as_ref()
            .is_some_and(|champs| champs.contains_key(&id))
    };
    let outcome = adopt_build(
        &spec["rec"],
        &spec["core"],
        &catalog.db,
        known,
        Some(VERSION),
        page.lang,
    );
    let Some(outcome) = outcome else {
        return json!({ "builds": page.get("builds_v2"), "toasts": [], "switched": [], "log": [] });
    };
    let stored = page.get("builds_v2").unwrap_or(EMPTY_DOCUMENT);
    let data: BuildData = serde_json::from_str(stored).expect("the stored builds parse");
    let after = apply(data, outcome.action.clone());
    json!({
        "builds": serde_json::to_string(&after).expect("builds serialize"),
        "toasts": ["builds.savedToast"],
        "switched": ["builds"],
        "log": [outcome.log_line()],
    })
}

fn run_pure(op: &str, spec: &Value, catalog: &Catalog) -> Value {
    let page = Page::new(spec);
    let context = page.context();
    match op {
        "compat" => compatible_recommendation(&spec["rec"], &context, &catalog.db),
        "matches" => json!(recommendation_matches(&spec["rec"], &context)),
        "context" => json!({
            "context": {
                "championId": context.champion_id,
                "mode": context.mode,
                "modeVariant": null,
                "role": context.role,
                "position": context.position,
                "region": context.region,
                "tier": context.tier,
                "assetVersion": context.asset_version,
            },
            "key": context.key(true),
            "keyWithoutAssets": context.key(false),
        }),
        other => panic!("unknown pure op {other}"),
    }
}

// The banner cases.

fn run_banner(spec: &Value, catalog: &Catalog) -> Value {
    use companion_core::shell::{banner_champion, banner_text, BannerSources};
    let lang = spec["lang"]
        .as_str()
        .and_then(Lang::from_code)
        .unwrap_or(Lang::En);
    let champs = catalog.assets.champs.clone().unwrap_or_default();
    let name_of = |id: i64| champs.get(&id).map(|champ| champ.name.clone());
    let normalize = companion_core::context::normalize;
    let live_name = spec["live"]["champion"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let live = (spec["live"]["inGame"] == json!(true)).then(|| {
        let id = champs
            .iter()
            .find(|(_, champ)| {
                normalize(&champ.name) == normalize(&live_name)
                    || normalize(&champ.slug) == normalize(&live_name)
            })
            .map(|(id, _)| *id);
        (id, live_name.as_str())
    });
    let stored: Option<Value> = spec["store"]["lastChamp_v1"]
        .as_str()
        .and_then(|raw| serde_json::from_str(raw).ok());
    let last_id = stored.as_ref().and_then(|last| {
        last["id"]
            .as_i64()
            .or_else(|| last["id"].as_str()?.parse().ok())
    });
    let last_name = stored
        .as_ref()
        .and_then(|last| last["name"].as_str())
        .unwrap_or_default()
        .to_owned();
    let banner_name = spec["bannerChamp"]["name"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let sources = BannerSources {
        live,
        match_context: spec
            .get("match")
            .map(|context| context["championId"].as_i64()),
        draft_name: spec["draft"]["name"].as_str(),
        banner: spec["bannerChamp"]["id"]
            .as_i64()
            .map(|id| (id, banner_name.as_str())),
        last: last_id.map(|id| (id, last_name.as_str())),
        recent: spec["profile"]["matches"][0]["championId"].as_i64(),
    };
    let resolved = banner_champion(&sources, name_of);
    json!({
        "resolved": resolved.as_ref().map(|(id, name)| json!({ "id": id, "name": name })),
        "text": banner_text(resolved.as_ref(), lang),
    })
}

// The chain cases.

struct Chain {
    page: Page,
    metas: Vec<u64>,
    items: Vec<u64>,
    pending: Vec<(&'static str, u64, String, Value)>,
    logs: Vec<String>,
}

impl Chain {
    fn record_meta(&mut self, outcome: AfterMeta) {
        match outcome {
            AfterMeta::Proceed { pro, rec } => {
                if let Some(pro) = pro {
                    self.pending
                        .push(("fetch_probuilds", pro.seq, pro.key, pro.args));
                }
                self.pending
                    .push(("fetch_recommendations", rec.seq, String::new(), rec.args));
            }
            AfterMeta::Restarted(seq) => self.metas.push(seq),
            AfterMeta::Failed => self.log_failure(),
            AfterMeta::Stale => {}
        }
    }

    fn log_failure(&mut self) {
        if let EmptyBox::Card { card, .. } = &self.page.detail.empty {
            if let Some(diagnostic) = &card.diagnostic {
                self.logs.push(format!("Empfehlungen: {}", diagnostic.text));
            }
        }
    }

    fn summary(&self, label: &str) -> Value {
        let detail = &self.page.detail;
        let lang = self.page.lang;
        let rendered: Vec<String> = match detail.view.as_ref().map(|view| &view.variants) {
            Some(HostView::Content(variants)) => variants
                .cards
                .iter()
                .map(|card| {
                    card.icons
                        .iter()
                        .filter_map(|part| match part {
                            IconPart::Img(image) => image.title.clone(),
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                        .join(",")
                })
                .collect(),
            _ => Vec::new(),
        };
        json!({
            "step": label,
            "empty": project_empty(detail, lang),
            "contentHidden": detail.content_hidden,
            "headName": detail.head.name,
            "rendered": rendered,
            "pro": project_pro(detail, lang),
            "matchups": project_matchups(detail),
            "recSeq": detail.seq(),
            "invokes": self.pending.iter().map(|(command, _, _, args)| json!({ "command": command, "args": args })).collect::<Vec<_>>(),
            "metaWaits": self.metas.len(),
            "itemWaits": self.items.len(),
            "logs": self.logs,
        })
    }
}

fn run_chain(spec: &Value, catalog: &Catalog) -> Value {
    let mut chain = Chain {
        page: Page::new(spec),
        metas: Vec::new(),
        items: Vec::new(),
        pending: Vec::new(),
        logs: Vec::new(),
    };
    let mut out = Vec::new();
    for (index, step) in spec["steps"].as_array().expect("steps").iter().enumerate() {
        let op = step["op"].as_str().expect("an op");
        let error = step.get("err").and_then(Value::as_str).map(str::to_owned);
        match op {
            "load" => {
                chain.page.input = step["name"].as_str().unwrap_or_default().to_owned();
                let champion = step["champion"].as_i64().expect("a champion");
                chain.page.detail.champion = Some(champion);
                let context = chain.page.context();
                let seq = chain.page.detail.begin(champion, context);
                chain.metas.push(seq);
            }
            "meta" => {
                let seq = chain.metas[step["n"].as_u64().expect("n") as usize];
                let now = chain.page.context();
                let champ = chain.page.champ(catalog);
                let lang = chain.page.lang;
                let result = error.map_or(Ok(()), Err);
                let outcome =
                    chain
                        .page
                        .detail
                        .meta_settled(seq, result, &now, champ.as_ref(), lang);
                chain.record_meta(outcome);
            }
            "items" => {
                let seq = chain.items[step["n"].as_u64().expect("n") as usize];
                let now = chain.page.context();
                let result = error.map_or(Ok(()), Err);
                let outcome = chain.page.with_inputs(catalog, |detail, inputs| {
                    detail.items_settled(seq, result, &now, inputs)
                });
                match outcome {
                    AfterItems::Rendered { syn: Some(syn) } => {
                        chain
                            .pending
                            .push(("fetch_synergies", syn.seq, syn.key, syn.args))
                    }
                    AfterItems::Restarted(seq) => chain.metas.push(seq),
                    AfterItems::Failed => chain.log_failure(),
                    _ => {}
                }
            }
            "answer" => {
                let index = step["call"].as_u64().expect("call") as usize;
                let (command, seq, key, _) = chain.pending[index].clone();
                let now = chain.page.context();
                let result = match &error {
                    Some(error) => Err(error.clone()),
                    None => Ok(step["ok"].clone()),
                };
                match command {
                    "fetch_recommendations" => {
                        let lang = chain.page.lang;
                        match chain.page.detail.rec_settled(seq, result, &now, lang) {
                            AfterRec::WaitItems => chain.items.push(seq),
                            AfterRec::Restarted(seq) => chain.metas.push(seq),
                            AfterRec::Failed => chain.log_failure(),
                            _ => {}
                        }
                    }
                    "fetch_probuilds" => {
                        let lang = chain.page.lang;
                        let result = result.map(|pb| {
                            let rows = pb["matches"].as_array().map_or(0, Vec::len);
                            (pb, rows)
                        });
                        chain
                            .page
                            .detail
                            .pro_settled(seq, &key, result, &now, 0, lang);
                    }
                    _ => {
                        let failed = result.as_ref().err().cloned();
                        let current = chain.page.detail.is_current(seq) && key == now.key(true);
                        chain.page.with_inputs(catalog, |detail, inputs| {
                            detail.syn_settled(seq, &key, result, &now, inputs)
                        });
                        if let (Some(error), true) = (failed, current) {
                            chain.logs.push(format!("Synergien: {error}"));
                        }
                    }
                }
            }
            "mode" => chain.page.mode = normalize_mode(step["mode"].as_str()),
            "pos" => chain.page.rec_pos = step["pos"].as_str().expect("a lane").to_owned(),
            "store" => {
                chain.page.store.insert(
                    step["key"].as_str().expect("key").to_owned(),
                    step["value"].as_str().expect("value").to_owned(),
                );
            }
            "itemVersion" => {
                chain.page.item_version = step["value"].as_str().expect("a version").to_owned()
            }
            "retry" => {
                let champion = chain.page.detail.champion.expect("a champion to retry");
                let context = chain.page.context();
                let seq = chain.page.detail.begin(champion, context);
                chain.metas.push(seq);
            }
            "lang" => {
                chain.page.lang =
                    Lang::from_code(step["lang"].as_str().expect("a language")).expect("known");
                chain
                    .page
                    .with_inputs(catalog, |detail, inputs| detail.language_changed(inputs));
            }
            other => panic!("unknown chain op {other}"),
        }
        out.push(chain.summary(&format!("{index}:{op}")));
    }
    Value::Array(out)
}

#[test]
fn every_golden_case_is_reproduced() {
    let cases = golden();
    assert!(
        cases.len() >= 146,
        "the golden file records the rec_model cases, has {}",
        cases.len()
    );
    let catalog = catalog(&cases);
    let mut diverging = Vec::new();
    for case in &cases {
        if case.id == "catalog" {
            continue;
        }
        assert_eq!(
            case.function, "Date.__recModelOracle",
            "case {} was recorded through the oracle bridge",
            case.id
        );
        let op = case.args[0].as_str().expect("an op");
        let spec = &case.args[1];
        let actual = match op {
            "render" => run_render(spec, &catalog),
            "head" => run_head(spec, &catalog),
            "synergies" => run_synergies(spec, &catalog),
            "pro" => run_pro(spec),
            "import" => run_import(spec, &catalog),
            "adopt" => run_adopt(spec, &catalog),
            "chain" => run_chain(spec, &catalog),
            "banner" => run_banner(spec, &catalog),
            other => run_pure(other, spec, &catalog),
        };
        let outcome = std::panic::catch_unwind(|| assert_json_close(&actual, &case.result));
        if outcome.is_err() {
            diverging.push(case.id.clone());
            if diverging.len() <= 3 {
                eprintln!(
                    "case {} diverges\n  rust: {actual}\n  js:   {}",
                    case.id, case.result
                );
            }
        }
    }
    assert!(
        diverging.is_empty(),
        "{} of {} golden cases diverge: {diverging:?}",
        diverging.len(),
        cases.len() - 1
    );
}
