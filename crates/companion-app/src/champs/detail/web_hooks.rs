//! Test hooks of the web build. The Live Suite specs of the champion page
//! read and drive JS globals of the old UI: `LolData.champs`, `LolData.items`,
//! `LolData.abilityIconUrl`, `LolData.itemAllowed`, `lastRec`,
//! `lastRecChampObj`, `renderRecommendations(rec, champ)`,
//! `renderRunesInto(container, rec, headSlot)` and `onAppModeChange`. The
//! Dioxus build publishes the same names over the Rust state: the catalog
//! rows and the shown recommendation as JSON, the URL builder, the item rule
//! and the rune renderer as synchronous calls into the Rust model, and the
//! render and the mode switch as messages into the page. The web build is
//! only ever served to the preview; the desktop shell has no such globals.

use companion_core::assets_url::Assets;
use companion_core::i18n::Lang;
use companion_core::rec_model::{runes_view, Img, RuneColumn, RunePageView, RunesView};
use serde_json::{json, Map, Value};

use crate::state::AppState;

/// An image of a view as a node of the web hooks' DOM builder.
fn img_json(img: &Img) -> Value {
    let mut attrs = Map::new();
    if let Some(cls) = &img.cls {
        attrs.insert("class".to_owned(), json!(cls));
    }
    if let Some(title) = &img.title {
        attrs.insert("title".to_owned(), json!(title));
    }
    attrs.insert("alt".to_owned(), json!(img.alt()));
    if let Some(src) = &img.src {
        attrs.insert("src".to_owned(), json!(src));
    }
    json!({ "tag": "img", "attrs": attrs, "text": null, "children": [] })
}

/// A DOM node for the hook's builder: tag, attributes, text, children.
fn node(tag: &str, attrs: Value, text: Option<String>, children: Vec<Value>) -> Value {
    json!({ "tag": tag, "attrs": attrs, "text": text, "children": children })
}

fn class(name: &str) -> Value {
    json!({ "class": name })
}

fn column_node(column: &RuneColumn) -> Value {
    match column {
        RuneColumn::Board(board) => {
            let mut children = Vec::new();
            if !board.paths.is_empty() {
                children.push(node("div", class("rune-paths"), None, board.paths.iter().map(img_json).collect()));
            }
            children.push(node("div", class("rune-board-name"), Some(board.name.clone()), Vec::new()));
            for slot in &board.slots {
                let options = slot
                    .options
                    .iter()
                    .map(|option| {
                        let mut parts = vec![img_json(&option.img)];
                        if option.selected {
                            parts.push(node("span", json!({ "class": "rune-selected-mark", "aria-hidden": "true" }), Some("\u{2713}".to_owned()), Vec::new()));
                        }
                        node("span", class(if option.selected { "rune-option is-selected" } else { "rune-option" }), None, parts)
                    })
                    .collect();
                children.push(node("div", class(if slot.keystone { "rune-slot keystone" } else { "rune-slot" }), None, options));
            }
            let mut attrs = class(if board.primary { "rune-board primary" } else { "rune-board secondary" });
            if let Some(tint) = board.tint {
                attrs["style"] = json!(format!("--tree-tint: {tint};"));
            }
            node("div", attrs, None, children)
        }
        RuneColumn::Compact { primary, keystone, row } => {
            let mut children: Vec<Value> = keystone.iter().map(img_json).collect();
            children.push(node("div", class("rune-row"), None, row.iter().map(img_json).collect()));
            node("div", class(if *primary { "rune-tree primary" } else { "rune-tree secondary" }), None, children)
        }
        RuneColumn::Stack { children } => node("div", class("rune-secondary-stack"), None, children.iter().map(column_node).collect()),
        RuneColumn::Shards { rows } => node(
            "div",
            class("rune-shards"),
            None,
            rows.iter()
                .map(|row| {
                    node("div", class("rune-shard-row"), None, row.iter().map(|option| {
                        let mut parts: Vec<Value> = option.img.iter().map(img_json).collect();
                        if let Some(dot) = &option.dot {
                            parts.push(node("span", class(if option.selected { "shard-dot on" } else { "shard-dot" }), Some(dot.clone()), Vec::new()));
                        }
                        if option.selected {
                            parts.push(node("span", json!({ "class": "rune-selected-mark", "aria-hidden": "true" }), Some("\u{2713}".to_owned()), Vec::new()));
                        }
                        node("span", class(if option.selected { "rune-shard-option is-selected" } else { "rune-shard-option" }), None, parts)
                    }).collect())
                })
                .collect(),
        ),
    }
}

fn page_node(page: &RunePageView) -> Value {
    node(
        "div",
        class("rune-page blitz"),
        None,
        vec![node(
            "div",
            class("rune-page-grid"),
            None,
            page.columns.iter().map(column_node).collect(),
        )],
    )
}

/// The rune area of `rec` as the hook builds it: the tab row (or `null`) and
/// the shown page (or `null`), the same elements the section paints.
fn runes_tree(view: &RunesView) -> Value {
    let tabs = view.tabs.as_ref().map(|tabs| {
        node(
            "div",
            class("rune-combos"),
            None,
            tabs.iter()
                .enumerate()
                .map(|(index, tab)| {
                    let active = index == view.shown;
                    let mut children: Vec<Value> = tab.icon.iter().map(img_json).collect();
                    let mut col = Vec::new();
                    if let Some(wr) = &tab.wr {
                        col.push(node("span", class("wr"), Some(wr.clone()), Vec::new()));
                    }
                    if let Some(games) = &tab.games {
                        col.push(node("span", class("games"), Some(games.clone()), Vec::new()));
                    }
                    if !col.is_empty() {
                        children.push(node("div", class("k-col"), None, col));
                    }
                    node(
                        "button",
                        json!({
                            "class": if active { "loadout-keychip active" } else { "loadout-keychip" },
                            "type": "button",
                            "aria-pressed": if active { "true" } else { "false" },
                        }),
                        None,
                        children,
                    )
                })
                .collect(),
        )
    });
    json!({ "tabs": tabs, "page": view.page.as_ref().map(page_node) })
}

/// `renderRunesInto(container, rec)` over the catalog of the call.
fn render_runes_json(assets: &Assets, rec: &Value, lang: Lang) -> Value {
    runes_tree(&runes_view(assets, rec, lang))
}

/// Installs the hooks once and keeps the published data in step with the
/// page and the catalogs.
pub(crate) fn use_web_hooks(state: &AppState) {
    #[cfg(target_arch = "wasm32")]
    imp::use_hooks(state);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = state;
}

/// The script that publishes the page and the catalogs. Other hooks (the
/// overlay cards, the profile) keep fields of their own on `window.LolData`,
/// and a spec may add champions to `LolData.champs`: the object and its tables
/// are merged into, never replaced, and a catalog that is not loaded leaves
/// its table as it is.
fn publish_script(detail: &Value, champs: &Value, items: &Value) -> String {
    format!(
        "window.__companionDetail = {detail};\n\
         const data = window.LolData = window.LolData || {{}};\n\
         const merge = (key, table) => {{ if (table) data[key] = Object.assign(data[key] || {{}}, table); }};\n\
         merge(\"champs\", {champs});\n\
         merge(\"items\", {items});"
    )
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use super::*;
    use crate::champs::detail::{item_db, with_inputs};
    use crate::data::static_data::CatalogState;
    use companion_core::assets_url::ChampionAsset;
    use companion_core::items::ItemContext;
    use dioxus::prelude::*;
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = Reflect, js_name = set)]
        fn reflect_set(target: &JsValue, key: &JsValue, value: &JsValue) -> bool;
    }

    /// Puts a value on `window` under `name`.
    fn expose(name: &str, value: &JsValue) {
        if let Some(window) = web_sys::window() {
            reflect_set(&JsValue::from(window), &JsValue::from_str(name), value);
        }
    }

    /// The JS side of the hooks: the globals call the Rust closures and build
    /// the rune DOM from the node tree.
    const SCRIPT: &str = r#"
const build = (spec) => {
  const element = document.createElement(spec.tag);
  for (const [name, value] of Object.entries(spec.attrs || {})) element.setAttribute(name, value);
  if (spec.text != null) element.textContent = spec.text;
  for (const child of spec.children || []) element.appendChild(build(child));
  if (spec.tag === "img") { element.decoding = "async"; if (!spec.attrs || !("src" in spec.attrs)) element.hidden = true; }
  return element;
};
window.renderRunesInto = (container, rec, headSlot = null) => {
  const tree = JSON.parse(window.__companionRunesInto(JSON.stringify(rec ?? null)));
  container.innerHTML = "";
  if (headSlot) headSlot.innerHTML = "";
  if (tree.tabs) (headSlot || container).appendChild(build(tree.tabs));
  if (tree.page) container.appendChild(build(tree.page));
};
window.renderRecommendations = (rec, champ) => dioxus.send({ op: "render", rec, champ: champ ?? null });
window.onAppModeChange = (mode) => dioxus.send({ op: "mode", mode: String(mode) });
const data = window.LolData = window.LolData || {};
data.abilityIconUrl = (champion, key) => window.__companionAbilityIconUrl(JSON.stringify(champion ?? null), String(key ?? "")) || null;
data.itemAllowed = (id, context, purpose = "recommendation") => window.__companionItemAllowed(Number(id), JSON.stringify(context ?? null), String(purpose)) === "true";
if (!Object.getOwnPropertyDescriptor(window, "lastRec")) {
  Object.defineProperty(window, "lastRec", { configurable: true, get: () => window.__companionDetail?.lastRec ?? null });
  Object.defineProperty(window, "lastRecChampObj", { configurable: true, get: () => window.__companionDetail?.lastRecChampObj ?? null });
}
return "installed";
"#;

    pub fn use_hooks(state: &AppState) {
        use_hook({
            let state = state.clone();
            move || {
                let runes_state = state.clone();
                let runes = Closure::<dyn Fn(String) -> String>::new(move |rec: String| {
                    let rec: Value = serde_json::from_str(&rec).unwrap_or(Value::Null);
                    let assets = runes_state.data.static_data.assets();
                    render_runes_json(&assets, &rec, runes_state.lang_peek()).to_string()
                });
                expose("__companionRunesInto", runes.as_ref());
                runes.forget();

                let icon_state = state.clone();
                let ability = Closure::<dyn Fn(String, String) -> String>::new(
                    move |champion: String, key: String| {
                        let champion: Option<ChampionAsset> = serde_json::from_str(&champion).ok();
                        let assets = icon_state.data.static_data.assets();
                        champion
                            .and_then(|champion| assets.ability_icon_url_of(&champion, &key))
                            .unwrap_or_default()
                    },
                );
                expose("__companionAbilityIconUrl", ability.as_ref());
                ability.forget();

                let rule_state = state.clone();
                let allowed = Closure::<dyn Fn(f64, String, String) -> String>::new(
                    move |id: f64, context: String, purpose: String| {
                        let context: Value = serde_json::from_str(&context).unwrap_or(Value::Null);
                        let Some(db) = item_db(&rule_state) else {
                            return "false".to_owned();
                        };
                        let legal = id.fract() == 0.0
                            && db
                                .availability_named(
                                    id as i64,
                                    &ItemContext::from_json(&context),
                                    &purpose,
                                )
                                .legal;
                        legal.to_string()
                    },
                );
                expose("__companionItemAllowed", allowed.as_ref());
                allowed.forget();

                spawn(async move {
                    let mut channel = dioxus::document::eval(SCRIPT);
                    while let Ok(message) = channel.recv::<Value>().await {
                        handle(&state, message);
                    }
                });
            }
        });

        // The data globals follow the page and the catalogs.
        let publish = state.clone();
        use_effect(move || {
            if !crate::data::tab_visible(&publish) {
                return;
            }
            let page = publish.data.champs.detail.page.read();
            let last_rec = page.last_rec.clone();
            let last_champ = page.last_champ.clone();
            drop(page);
            let loaded = publish.data.static_data.state.read();
            let champs = match &loaded.meta {
                CatalogState::Ready(meta) => {
                    serde_json::to_value(&meta.champions).unwrap_or(Value::Null)
                }
                _ => Value::Null,
            };
            drop(loaded);
            let items = item_db(&publish)
                .map(|db| serde_json::to_value(db.items()).unwrap_or(Value::Null))
                .unwrap_or(Value::Null);
            let script = publish_script(
                &json!({ "lastRec": last_rec, "lastRecChampObj": last_champ }),
                &champs,
                &items,
            );
            let _ = dioxus::document::eval(&script);
        });
    }

    fn handle(state: &AppState, message: Value) {
        match message.get("op").and_then(Value::as_str) {
            Some("render") => {
                let rec = message.get("rec").cloned().unwrap_or(Value::Null);
                let champ: Option<ChampionAsset> = message
                    .get("champ")
                    .and_then(|champ| serde_json::from_value(champ.clone()).ok());
                let assets = state.data.static_data.assets();
                let db = item_db(state).unwrap_or_default();
                let mut page = state.data.champs.detail.page;
                with_inputs(state, &db, &assets, |inputs| {
                    page.write().render(&rec, champ.as_ref(), inputs)
                });
            }
            Some("mode") => {
                let mode = message.get("mode").and_then(Value::as_str);
                state.set_mode(companion_core::shell::normalize_mode(mode));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogs_merge_into_an_existing_loldata() {
        let script = publish_script(
            &json!({}),
            &json!({ "103": { "name": "Ahri" } }),
            &Value::Null,
        );
        assert!(
            script.contains("window.LolData = window.LolData || {}"),
            "{script}"
        );
        assert!(
            script.contains("Object.assign(data[key] || {}, table)"),
            "{script}"
        );
        assert!(
            script.contains(r#"merge("champs", {"103":{"name":"Ahri"}})"#),
            "{script}"
        );
        assert!(script.contains(r#"merge("items", null)"#), "{script}");
        for replacing in ["data.champs =", "data.items =", "window.LolData = {"] {
            assert!(
                !script.contains(replacing),
                "{replacing} replaces what other hooks put there: {script}"
            );
        }
    }

    fn count(tree: &Value, class_name: &str) -> usize {
        let own = usize::from(
            tree.get("attrs")
                .and_then(|attrs| attrs.get("class"))
                .and_then(Value::as_str)
                .is_some_and(|class| class.split(' ').any(|part| part == class_name)),
        );
        own + tree
            .get("children")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|child| count(child, class_name))
            .sum::<usize>()
    }

    #[test]
    fn two_pages_without_statistics_build_one_page_and_two_tabs() {
        let rec = json!({ "runePages": [
            { "runes": [], "secondary": [], "shards": [] },
            { "runes": [], "secondary": [], "shards": [] },
        ] });
        let tree = render_runes_json(&Assets::default(), &rec, Lang::En);
        assert_eq!(count(&tree["page"], "rune-page"), 1);
        assert_eq!(count(&tree["tabs"], "loadout-keychip"), 2);
    }

    #[test]
    fn no_pages_build_nothing() {
        let tree = render_runes_json(&Assets::default(), &json!({ "runePages": [] }), Lang::En);
        assert_eq!(tree, json!({ "tabs": null, "page": null }));
    }
}
