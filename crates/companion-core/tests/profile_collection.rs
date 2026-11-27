//! Golden tests for the `profile_collection` module: the rarity of a skin,
//! the splash URL, the page of the collection for every state of its controls
//! and the splash lightbox, pinned against `tests/golden/profile_collection.json`
//! (recorded from the running ui/profile-view.js by
//! tools/oracle/cases/profile_collection.mjs). The recorded JS runs under the
//! real i18n of ui/i18n.js; the Rust side translates through
//! `companion_core::i18n`.
//!
//! The cases that depend on the load chain (an answer that fails, arrives late
//! or finds the page gone, the session cache) are the app's: they run in
//! `companion-app` against the same golden file.

mod common;

use common::{assert_json_close, load_golden, GoldenCase};
use companion_core::assets_url::Assets;
use companion_core::i18n::{t, Lang};
use companion_core::profile_collection::view::{allowed_image_url, ShowAll};
use companion_core::profile_collection::{
    key_action, key_table, lightbox_view, page_view, rarity_bucket, skin_splash_url, Card,
    Category, ChampFilter, Collator, Collection, Env, Grouping, Inputs, KeyAction, PageView,
    SkinEntry, ViewState,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const DATA_URI: &str = "data:image/png;base64,iVBORw0KGgo=";

fn case<'a>(cases: &'a [GoldenCase], id: &str) -> &'a GoldenCase {
    cases
        .iter()
        .find(|case| case.id == id)
        .unwrap_or_else(|| panic!("the golden file records `{id}`"))
}

fn assets_of(catalog: &Value, champs: Option<&Value>) -> Assets {
    let version = catalog["version"].as_str().expect("a version").to_owned();
    let table: BTreeMap<i64, _> = champs
        .unwrap_or(&catalog["champs"])
        .as_object()
        .expect("a table")
        .iter()
        .map(|(id, row)| {
            (
                id.parse().expect("an id"),
                serde_json::from_value(row.clone()).expect("a champion row"),
            )
        })
        .collect();
    Assets {
        version: Some(version.clone()),
        meta_version: Some(version),
        champs: Some(table),
        ..Assets::default()
    }
}

fn lang_of(spec: &Value) -> Lang {
    Lang::from_code(spec["lang"].as_str().unwrap_or("en")).expect("a language")
}

#[test]
fn the_rarity_of_a_skin_reproduces_the_js_golden() {
    let cases = load_golden("profile_collection");
    let golden = case(&cases, "rarity-buckets");
    let skins: Vec<SkinEntry> = golden.args[1]["skins"]
        .as_array()
        .expect("skins")
        .iter()
        .map(|skin| serde_json::from_value(skin.clone()).expect("a skin"))
        .collect();
    let recorded = golden.result.as_array().expect("buckets");
    assert_eq!(skins.len(), recorded.len());
    for (index, (skin, expected)) in skins.iter().zip(recorded).enumerate() {
        let bucket = rarity_bucket(skin.name.as_str(), skin.rarity.as_str());
        assert_eq!(
            json!(bucket.class()),
            *expected,
            "skin {index} ({:?}, {:?})",
            skin.name,
            skin.rarity
        );
    }
}

#[test]
fn the_splash_url_reproduces_the_js_golden() {
    let cases = load_golden("profile_collection");
    let catalog = case(&cases, "catalog").result.clone();
    let golden = case(&cases, "splash-urls");
    let assets = assets_of(&catalog, None);
    let pairs = golden.args[1]["pairs"].as_array().expect("pairs");
    let recorded = golden.result.as_array().expect("urls");
    for (pair, expected) in pairs.iter().zip(recorded) {
        let url = skin_splash_url(&assets, pair[0].as_i64(), pair[1].as_i64());
        assert_eq!(json!(url), *expected, "{pair}");
    }
    let bare = case(&cases, "splash-no-catalog");
    let none = assets_of(&catalog, Some(&json!({})));
    assert_eq!(
        json!(skin_splash_url(&none, Some(103), Some(14))),
        bare.result[0],
        "without the champion catalog there is no splash"
    );
}

/// The shape both sides reduce to: what the model decides, without the
/// attributes the component adds (roles, labels of the groups of buttons).
fn card_json(card: &Card, hydrated: bool) -> Value {
    match card {
        Card::Skin(skin) => json!({
            "cls": format!("col-card r-{}{}", skin.rarity.class(), if skin.owned { "" } else { " not-owned" }),
            "artCls": "col-art",
            "img": skin.splash.as_ref().map(|src| json!({"src": src, "alt": skin.alt, "loading": "lazy", "decoding": "async"})),
            "mono": null,
            "badge": skin.chromas.as_ref().map(|badge| json!({"text": badge.text, "title": badge.title})),
            "name": {"text": skin.name, "title": skin.name_title.clone().unwrap_or_default()},
            "sub": {"gem": true, "text": skin.sub},
            "preview": {"aria": skin.preview_aria},
        }),
        Card::Plain(plain) => {
            let img = match (&plain.img, hydrated && plain.hydrate.is_some()) {
                (Some(src), _) => Some(
                    json!({"src": src, "alt": plain.alt, "loading": "lazy", "decoding": "async"}),
                ),
                (None, true) => {
                    Some(json!({"src": DATA_URI, "alt": "", "loading": "", "decoding": "async"}))
                }
                (None, false) => None,
            };
            json!({
                "cls": "col-card",
                "artCls": plain.art_class,
                "img": img,
                "mono": plain.mono,
                "badge": null,
                "name": plain.name.as_ref().map(|name| json!({"text": name, "title": name})),
                "sub": plain.sub.as_ref().map(|sub| json!({"gem": false, "text": sub})),
                "preview": null,
                "cardTitle": plain.title.clone().unwrap_or_default(),
            })
        }
    }
}

fn page_json(view: &PageView, hydrated: bool) -> Value {
    let buttons = |list: &[companion_core::profile_collection::view::ToggleButton]| {
        list.iter()
            .map(|button| json!({"text": button.text, "i18n": button.key, "pressed": button.pressed.to_string()}))
            .collect::<Vec<_>>()
    };
    let mut topbar = vec![json!(buttons(&view.categories))];
    if let Some(groupings) = &view.groupings {
        topbar.push(json!(buttons(groupings)));
    }
    json!({
        "topbar": topbar,
        "sum": view.rail.sum.iter().map(|sum| json!({
            "label": sum.label,
            "value": sum.value.to_string(),
            "unit": sum.unit,
        })).collect::<Vec<_>>(),
        "rarity": view.rail.rarity.as_ref().map(|cells| cells.iter().map(|cell| json!({
            "cls": format!("col-rarity-cell r-{}{}", cell.rarity.class(), if cell.count > 0 { "" } else { " zero" }),
            "n": cell.count.to_string(),
            "label": cell.label,
        })).collect::<Vec<_>>()),
        "placeholder": view.rail.search_placeholder,
        "champs": view.rail.champs.as_ref().map(|chips| chips.iter().map(|chip| json!({
            "cls": if chip.dim { "col-champ dim" } else { "col-champ" },
            "title": chip.title,
            "pressed": chip.pressed.to_string(),
            "text": chip.text,
            "img": chip.icon,
        })).collect::<Vec<_>>()),
        "head": {
            "cat": view.content.category_label,
            "hits": view.content.hits,
            "switch": view.content.show_all.map(|pressed| pressed.to_string()),
        },
        "loadingCard": view.content.catalog_card,
        "emptyCard": view.content.empty,
        "groups": view.content.groups.iter().map(|group| json!({
            "title": group.title,
            "count": group.count,
            "grid": group.grid_class,
            "cards": group.cards.iter().map(|card| card_json(card, hydrated)).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

/// The same shape out of a recorded projection.
fn recorded_json(step: &Value) -> Value {
    let groups: Vec<Value> = step["content"]["groups"]
        .as_array()
        .expect("groups")
        .iter()
        .map(|group| {
            let cards: Vec<Value> = group["cards"]
                .as_array()
                .expect("cards")
                .iter()
                .map(|card| {
                    let plain = card["preview"].is_null();
                    let mut out = json!({
                        "cls": card["cls"],
                        "artCls": card["art"]["cls"],
                        "img": card["art"]["img"].as_object().map(|img| json!({
                            // `loading` is an expando the card builders set; the
                            // hydrated ward image has none.
                            "src": img["src"], "alt": img["alt"],
                            "loading": img.get("loading").cloned().unwrap_or_else(|| json!("")),
                            "decoding": img["decoding"],
                        })),
                        "mono": card["art"]["mono"].as_object().map(|mono| mono["text"].clone()),
                        "badge": card["art"]["badge"],
                        "name": card["art"]["cap"]["name"],
                        "sub": card["art"]["cap"]["sub"],
                        "preview": card["preview"].as_object().map(|preview| json!({"aria": preview["aria"]})),
                    });
                    if plain {
                        out["cardTitle"] = card["title"].clone();
                    } else {
                        out["name"] = json!({"text": card["art"]["cap"]["name"]["text"], "title": card["art"]["cap"]["name"]["title"]});
                    }
                    out
                })
                .collect();
            json!({
                "title": group["title"],
                "count": group["count"],
                "grid": group["grid"],
                "cards": cards,
            })
        })
        .collect();
    let buttons = |seg: &Value| -> Value {
        json!(seg["buttons"]
            .as_array()
            .expect("buttons")
            .iter()
            .map(|button| json!({
                "text": button["text"], "i18n": button["i18n"], "pressed": button["pressed"],
            }))
            .collect::<Vec<_>>())
    };
    let topbar: Vec<Value> = step["topbar"]
        .as_array()
        .expect("topbar")
        .iter()
        .map(buttons)
        .collect();
    let champs = step["rail"]["champs"]["buttons"].as_array().map(|chips| {
        chips
            .iter()
            .map(|chip| {
                json!({
                    "cls": chip["cls"],
                    "title": chip["title"],
                    "pressed": chip["pressed"],
                    "text": chip["text"],
                    "img": chip["img"]["src"],
                })
            })
            .collect::<Vec<_>>()
    });
    let cards = step["content"]["cards"].as_array().expect("cards");
    // The old UI builds the rail only when the category or the grouping
    // changes, so its "shown" count of a search goes stale while the search
    // narrows the cards. The port keeps the count live (it is the number of
    // cards on the page), which is what the label says; every other value of
    // the rail is the recorded one.
    let shown_cards: usize = groups
        .iter()
        .map(|group| group["cards"].as_array().map_or(0, Vec::len))
        .sum();
    let live_sum = |(index, sum): (usize, &Value)| {
        let live = step["rail"]["rarity"].is_null() && index == 1;
        json!({
            "label": sum["label"],
            "value": if live { json!(shown_cards.to_string()) } else { sum["value"].clone() },
            "unit": sum["unit"],
        })
    };
    json!({
        "topbar": topbar,
        "sum": step["rail"]["sum"].as_array().expect("sum").iter().enumerate().map(live_sum).collect::<Vec<_>>(),
        "rarity": step["rail"]["rarity"]["cells"].as_array().map(|cells| cells.iter().map(|cell| json!({
            "cls": cell["cls"], "n": cell["n"], "label": cell["label"],
        })).collect::<Vec<_>>()),
        "placeholder": step["rail"]["search"]["placeholder"],
        "champs": champs,
        "head": {
            "cat": step["content"]["head"]["cat"],
            "hits": step["content"]["head"]["hits"],
            "switch": step["content"]["head"]["switch"]["pressed"],
        },
        "loadingCard": cards.iter().any(|card| card["kind"] == "loading"),
        "emptyCard": cards.iter().any(|card| card["kind"] == "nodata profile-state"),
        "groups": groups,
    })
}

/// A page the JS drives with clicks and typing, replayed over the model.
struct Replay {
    state: ViewState,
    data: Collection,
    catalog_answer: Value,
    catalog: Option<Vec<SkinEntry>>,
    pending_query: Option<String>,
    assets: Assets,
    lang: Lang,
}

impl Replay {
    fn view(&self) -> PageView {
        let tr = |key: &str| t(key, self.lang).into_owned();
        let collator = Collator::root();
        let env = Env {
            assets: &self.assets,
            picker_assets: &self.assets,
            collator: &collator,
            t: &tr,
        };
        let inputs = Inputs {
            data: &self.data,
            catalog: self.catalog.as_deref(),
        };
        page_view(&inputs, &self.state, &env)
    }

    fn act(&mut self, action: &Value) {
        match action["op"].as_str().expect("an op") {
            "click" => {
                let selector = action["sel"].as_str().expect("a selector");
                let nth = action["nth"].as_u64().unwrap_or(0) as usize;
                match selector {
                    ".col-seg:not(.right) button" => {
                        self.state.set_category(Category::ALL[nth]);
                    }
                    ".col-seg.right button" => {
                        self.state.set_grouping(Grouping::ALL[nth]);
                    }
                    ".col-switch" => {
                        let known = self.catalog.is_some();
                        if self.state.toggle_show_all(known) == ShowAll::FetchCatalog {
                            self.state.catalog_loading = false;
                            let rows = match self.catalog_answer.get("catalog") {
                                Some(Value::Array(rows))
                                    if self.catalog_answer.get("reject").is_none() =>
                                {
                                    rows.iter()
                                        .map(|row| {
                                            serde_json::from_value(row.clone()).expect("a skin")
                                        })
                                        .collect()
                                }
                                _ => Vec::new(),
                            };
                            self.catalog = Some(rows);
                        }
                    }
                    ".col-champ" => {
                        let chips = self.view().rail.champs.expect("a picker");
                        match chips[nth].target {
                            ChampFilter::All => self.state.pick_all(),
                            ChampFilter::One(id) => self.state.pick_champion(id),
                        }
                    }
                    ".state-card .mini" => self.state.reset_search(),
                    other => panic!("an unknown selector {other}"),
                }
            }
            "type" => self.pending_query = Some(action["value"].as_str().expect("text").to_owned()),
            "debounce" => {
                if let Some(query) = self.pending_query.take() {
                    self.state.query = query;
                }
            }
            other => panic!("an action the model does not own: {other}"),
        }
    }
}

/// A case the page model decides alone: the data is there from the start.
fn replayable(spec: &Value) -> bool {
    let data_ok = match spec.get("owned") {
        None => true,
        Some(Value::Object(object)) => !object.is_empty() && !object.contains_key("reject"),
        Some(_) => false,
    };
    let actions_ok = spec["actions"].as_array().is_none_or(|actions| {
        actions.iter().all(|action| {
            ["click", "type", "debounce"].contains(&action["op"].as_str().unwrap_or(""))
        })
    });
    data_ok && actions_ok && spec.get("hold").is_none()
}

#[test]
fn the_page_reproduces_the_js_golden_for_every_state_of_its_controls() {
    let cases = load_golden("profile_collection");
    let catalog = case(&cases, "catalog").result.clone();
    let mut checked = 0;
    for golden in cases.iter().filter(|golden| golden.args[0] == "page") {
        assert_eq!(golden.function, "Date.__profileCollectionOracle");
        let spec = &golden.args[1];
        if !replayable(spec) {
            continue;
        }
        let owned = spec.get("owned").cloned().unwrap_or_else(|| json!(null));
        let owned_json = if owned.is_null() {
            // The oracle's default: the preview fixture.
            serde_json::to_value(preview_collection(&cases)).expect("the fixture")
        } else {
            owned
        };
        let mut replay = Replay {
            state: ViewState::default(),
            data: serde_json::from_value(owned_json).expect("a collection"),
            catalog_answer: spec.get("catalog").cloned().unwrap_or_else(|| {
                serde_json::to_value(preview_collection(&cases)).expect("the fixture")
            }),
            catalog: None,
            pending_query: None,
            assets: assets_of(&catalog, spec.get("champs")),
            lang: lang_of(spec),
        };
        let steps = golden.result["steps"].as_array().expect("steps");
        let actions = spec["actions"].as_array().cloned().unwrap_or_default();
        assert_eq!(steps.len(), actions.len() + 1, "{}", golden.id);
        // A ward without an emblem path gets its data URI when the backend
        // answers with one; any other answer leaves the monogram alone.
        let hydrated = match spec.get("asset") {
            None => true,
            Some(Value::String(uri)) => uri.starts_with("data:"),
            Some(_) => false,
        };
        let check = |replay: &Replay, step: &Value, label: &str| {
            let actual = page_json(&replay.view(), hydrated);
            let expected = recorded_json(step);
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                assert_json_close(&actual, &expected);
            }));
            if let Err(panic) = outcome {
                let message = panic
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                    .unwrap_or_default();
                panic!("case {} ({label}) diverges: {message}", golden.id);
            }
        };
        check(&replay, &steps[0], "open");
        for (index, action) in actions.iter().enumerate() {
            replay.act(action);
            check(&replay, &steps[index + 1], &format!("after {action}"));
        }
        checked += 1;
    }
    assert!(
        checked >= 60,
        "the golden file records the page cases: {checked}"
    );
}

/// The preview fixture (tools/preview/fixtures.js) the oracle ran the pages
/// over, as the golden file records it.
fn preview_collection(cases: &[GoldenCase]) -> Collection {
    serde_json::from_value(case(cases, "fixture-collection").result.clone()).expect("the fixture")
}

#[test]
fn the_lightbox_reproduces_the_js_golden() {
    let cases = load_golden("profile_collection");
    let catalog = case(&cases, "catalog").result.clone();
    let mut checked = 0;
    for golden in cases.iter().filter(|golden| golden.args[0] == "lightbox") {
        let spec = &golden.args[1];
        let lang = lang_of(spec);
        let tr = |key: &str| t(key, lang).into_owned();
        let assets = assets_of(&catalog, spec.get("champs"));
        let owned = spec.get("owned").cloned().unwrap_or_else(|| {
            serde_json::to_value(preview_collection(&cases)).expect("the fixture")
        });
        let mut state = ViewState::default();
        let data: Collection = serde_json::from_value(owned).expect("a collection");
        let mut catalog_rows: Option<Vec<SkinEntry>> = None;
        for action in spec["before"].as_array().cloned().unwrap_or_default() {
            match action["sel"].as_str() {
                Some(".col-switch") => {
                    state.toggle_show_all(false);
                    state.catalog_loading = false;
                    catalog_rows = Some(
                        preview_collection(&cases)
                            .catalog
                            .value()
                            .cloned()
                            .unwrap_or_default(),
                    );
                }
                Some(".col-seg.right button") => {
                    state.set_grouping(Grouping::ALL[action["nth"].as_u64().unwrap_or(0) as usize]);
                }
                other => panic!("an unknown action {other:?}"),
            }
        }
        let collator = Collator::root();
        let env = Env {
            assets: &assets,
            picker_assets: &assets,
            collator: &collator,
            t: &tr,
        };
        let view = page_view(
            &Inputs {
                data: &data,
                catalog: catalog_rows.as_deref(),
            },
            &state,
            &env,
        );
        let skins: Vec<_> = view
            .content
            .groups
            .iter()
            .flat_map(|group| group.cards.iter())
            .filter_map(|card| match card {
                Card::Skin(skin) => Some(skin),
                Card::Plain(_) => None,
            })
            .collect();
        let preview = spec["preview"].as_u64().unwrap_or(0) as usize;
        let lightbox = lightbox_view(&skins[preview].lightbox, &assets, &tr);
        let opened = &golden.result["steps"][0]["lightbox"];
        assert_eq!(opened["role"], "dialog", "{}", golden.id);
        assert_eq!(opened["modal"], "true", "{}", golden.id);
        assert_eq!(opened["label"], json!(lightbox.aria_label), "{}", golden.id);
        assert_eq!(
            opened["img"]["src"],
            json!(lightbox.splash),
            "{}",
            golden.id
        );
        if lightbox.splash.is_some() {
            assert_eq!(opened["img"]["title"], json!(lightbox.alt), "{}", golden.id);
            assert_eq!(opened["img"]["alt"], json!(lightbox.alt), "{}", golden.id);
        } else {
            assert!(
                opened["img"].is_null(),
                "{}: no splash, no image",
                golden.id
            );
        }
        assert_eq!(
            opened["bar"]["cls"],
            json!(lightbox.bar_class),
            "{}",
            golden.id
        );
        assert_eq!(
            opened["bar"]["title"],
            json!(lightbox.title),
            "{}",
            golden.id
        );
        assert_eq!(
            opened["bar"]["sub"]["text"],
            json!(lightbox.sub),
            "{}",
            golden.id
        );
        assert_eq!(
            opened["close"]["text"],
            json!(lightbox.close_text),
            "{}",
            golden.id
        );
        assert_eq!(golden.result["steps"][0]["focus"], "close", "{}", golden.id);

        // The keys and clicks: what the model says each does, against the
        // recorded effect on the DOM, the focus and the event flow.
        let mut open = true;
        for (index, action) in spec["actions"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .enumerate()
        {
            let step = &golden.result["steps"][index + 1];
            if let Some(key) = action["key"].as_str() {
                match (open, key_action(key)) {
                    (true, KeyAction::Close) => {
                        open = false;
                        assert_eq!(
                            step["prevented"],
                            json!(false),
                            "{} {key}: Escape is not cancelled",
                            golden.id
                        );
                        assert_eq!(
                            step["reachedBody"],
                            json!(0),
                            "{} {key}: Escape goes no further",
                            golden.id
                        );
                    }
                    (true, KeyAction::FocusClose) => {
                        assert_eq!(step["prevented"], json!(true), "{} {key}", golden.id);
                        assert_eq!(step["focus"], "close", "{} {key}", golden.id);
                    }
                    (true, KeyAction::Ignore) => {
                        assert_eq!(step["prevented"], json!(false), "{} {key}", golden.id);
                        assert_eq!(
                            step["reachedBody"],
                            json!(1),
                            "{} {key}: the key travels on",
                            golden.id
                        );
                    }
                    (false, _) => {
                        assert_eq!(
                            step["prevented"],
                            json!(false),
                            "{} {key}: no listener is left",
                            golden.id
                        );
                        assert_eq!(step["reachedBody"], json!(1), "{} {key}", golden.id);
                    }
                }
            } else if action.get("click").is_some() {
                open = false;
            }
            assert_eq!(
                !step["lightbox"].is_null(),
                open,
                "{} step {index}",
                golden.id
            );
        }
        checked += 1;
    }
    assert!(
        checked >= 15,
        "the golden file records the lightbox cases: {checked}"
    );
}

#[test]
fn every_rarity_class_has_its_gem_rule_and_its_colour_token_in_the_stylesheets() {
    // The class of a card names a rule of ui/profile.css, whose colour is a
    // `--rarity-*` token of ui/tokens.css; a class without them would show an
    // unstyled card.
    let profile = include_str!("../../../crates/companion-app/assets/profile.css");
    let tokens = include_str!("../../../crates/companion-app/assets/tokens.css");
    for rarity in companion_core::profile_collection::Rarity::ORDER {
        let class = rarity.class();
        let rule = profile
            .lines()
            .find(|line| line.starts_with(&format!(".r-{class} .col-gem")))
            .unwrap_or_else(|| panic!("a gem rule for .r-{class}"));
        let token = format!("--rarity-{class}");
        assert!(
            rule.contains(&format!("var({token}")),
            ".r-{class} paints its gem with a {token} token: {rule}"
        );
        assert!(tokens.contains(&token), "{token} is defined in tokens.css");
    }
}

#[test]
fn the_content_and_the_champion_picker_read_their_own_catalog() {
    // `renderContent` and `renderChampGrid` build at different moments: the
    // cards take the splash and the names of the content's snapshot, the
    // picker its portraits and names from its own.
    let cases = load_golden("profile_collection");
    let catalog = case(&cases, "catalog").result.clone();
    let full = assets_of(&catalog, None);
    let early = Assets::default();
    let data = preview_collection(&cases);
    let tr = |key: &str| key.to_owned();
    let collator = Collator::root();
    let view_of = |assets: &Assets, picker_assets: &Assets| {
        let env = Env {
            assets,
            picker_assets,
            collator: &collator,
            t: &tr,
        };
        page_view(
            &Inputs {
                data: &data,
                catalog: None,
            },
            &ViewState::default(),
            &env,
        )
    };
    let content_late = view_of(&full, &early);
    let chips = content_late.rail.champs.as_ref().expect("a picker");
    assert_eq!(
        chips.len(),
        1,
        "the early picker knows no champion: only `All`"
    );
    let splashes: Vec<_> = content_late
        .content
        .groups
        .iter()
        .flat_map(|group| group.cards.iter())
        .filter_map(|card| match card {
            Card::Skin(skin) => skin.splash.clone(),
            Card::Plain(_) => None,
        })
        .collect();
    assert_eq!(splashes.len(), 6, "the late content has its splashes");
    assert!(
        content_late
            .content
            .groups
            .iter()
            .all(|group| !group.title.starts_with('#')),
        "and its champion names"
    );

    let picker_late = view_of(&early, &full);
    assert!(
        picker_late
            .rail
            .champs
            .as_ref()
            .expect("a picker")
            .iter()
            .skip(1)
            .all(|chip| chip.icon.is_some()),
        "the late picker has its portraits"
    );
    assert!(
        picker_late
            .content
            .groups
            .iter()
            .all(|group| group.title.starts_with('#')),
        "while the early content shows ids"
    );
}

#[test]
fn the_sorted_names_cover_the_names_of_both_catalog_snapshots() {
    use companion_core::profile_collection::collation_names;
    let cases = load_golden("profile_collection");
    let catalog = case(&cases, "catalog").result.clone();
    let full = assets_of(&catalog, None);
    let early = Assets::default();
    let data = preview_collection(&cases);
    let both = collation_names(&data, None, &early, &full);
    let content_only = collation_names(&data, None, &full, &early);
    for name in ["Ahri", "Jinx", "Garen", "Star Guardian Ahri", "#103"] {
        assert!(both.iter().any(|known| known == name), "{name}: {both:?}");
        assert!(
            content_only.iter().any(|known| known == name),
            "{name}: {content_only:?}"
        );
    }
    assert!(
        both.windows(2).all(|pair| pair[0] < pair[1]),
        "sorted and without repeats"
    );
}

#[test]
fn the_keys_of_the_lightbox_are_one_table_the_script_reads() {
    assert_eq!(key_action("Escape"), KeyAction::Close);
    assert_eq!(key_action("Tab"), KeyAction::FocusClose);
    for other in ["Enter", " ", "ArrowRight", "a", "escape", "Esc", "tab"] {
        assert_eq!(key_action(other), KeyAction::Ignore, "{other}");
    }
    assert_eq!(key_table(), json!({"Escape": "close", "Tab": "focus"}));
}

#[test]
fn only_the_hosts_of_the_content_security_policy_pass_as_image_sources() {
    for url in [
        "https://ddragon.leagueoflegends.com/cdn/img/champion/splash/Ahri_14.jpg",
        "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/profile-icons/29.jpg",
        "https://blitz-cdn.blitz.gg/x.png",
        "https://blitz-cdn-plain.blitz.gg/x.png",
        "https://RAW.communitydragon.org/x.png",
    ] {
        assert_eq!(allowed_image_url(url), Some(url), "{url}");
    }
    for url in [
        "http://raw.communitydragon.org/x.png",
        "https://cdn.communitydragon.org/latest/ward/1",
        "https://example.com/x.png",
        "https://raw.communitydragon.org.evil.example/x.png",
        "https://user@raw.communitydragon.org/x.png",
        "https://raw.communitydragon.org:8443/x.png",
        "//raw.communitydragon.org/x.png",
        "data:image/png;base64,AAAA",
        "javascript:alert(1)",
        "",
        "https://",
        "https:///x.png",
    ] {
        assert_eq!(allowed_image_url(url), None, "{url}");
    }
}

#[test]
fn an_image_from_a_foreign_host_never_becomes_a_source() {
    let cases = load_golden("profile_collection");
    let catalog = case(&cases, "catalog").result.clone();
    let assets = assets_of(&catalog, None);
    let data: Collection = serde_json::from_value(json!({
        "icons": [{"id": 29, "img": "https://example.com/29.jpg"}],
        "wards": [{"id": 20, "name": "W", "img": "https://example.com/20.png"}],
        "emotes": [{"id": 2, "name": "E", "img": "http://raw.communitydragon.org/2.png"}],
    }))
    .expect("a collection");
    let tr = |key: &str| key.to_owned();
    let collator = Collator::root();
    let env = Env {
        assets: &assets,
        picker_assets: &assets,
        collator: &collator,
        t: &tr,
    };
    for (category, expected_icon) in [
        (
            Category::Icons,
            Some("https://ddragon.leagueoflegends.com/cdn/16.18.1/img/profileicon/29.png"),
        ),
        (Category::Wards, None),
        (Category::Emotes, None),
    ] {
        let state = ViewState {
            category,
            ..ViewState::default()
        };
        let view = page_view(
            &Inputs {
                data: &data,
                catalog: None,
            },
            &state,
            &env,
        );
        let Card::Plain(card) = &view.content.groups[0].cards[0] else {
            panic!("a plain card");
        };
        assert_eq!(card.img.as_deref(), expected_icon, "{category:?}");
        assert_eq!(
            card.hydrate, None,
            "{category:?}: a ward with a (refused) path is not fetched either"
        );
    }
}

#[test]
fn the_name_order_follows_the_table_only_while_it_holds_every_name() {
    use companion_core::champs_model::NameRanks;
    let mut ranks = NameRanks::default();
    let names = vec!["Ahri".to_owned(), "Zoe".to_owned(), "aatrox".to_owned()];
    let seq = ranks.request(&names);
    // A WebView whose collation puts "Zoe" first.
    assert!(ranks.apply(
        seq,
        vec!["Zoe".to_owned(), "aatrox".to_owned(), "Ahri".to_owned()]
    ));
    let covered = Collator::for_names(Some(&ranks), ["Ahri", "Zoe"]);
    assert_eq!(covered.compare("Zoe", "Ahri"), std::cmp::Ordering::Less);
    let missing = Collator::for_names(Some(&ranks), ["Ahri", "Zoe", "Brand"]);
    assert_eq!(
        missing.compare("Zoe", "Ahri"),
        std::cmp::Ordering::Greater,
        "a name the table does not hold sends the whole sort back to the root order"
    );
    assert_eq!(
        Collator::root().compare("Ahri", "Zoe"),
        std::cmp::Ordering::Less
    );
}
