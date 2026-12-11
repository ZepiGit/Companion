//! The builds manager as pure functions: every mutation of `builds_v2` the
//! Builds tab makes, and the view models its lists render. Ported from the
//! handlers and render functions behind `#tab-builds` in `ui/main.js`
//! (`moveBuildTo`, `toggleBuildItem`, the `build-new` handler, `renderBuild`,
//! `renderChips`, `popularItemsNotInBuild`, `filterChamps`, ...) and pinned
//! against the running JS through `tests/golden/builds_model.json`.
//!
//! The document is edited as the JSON object the JS stored. A build carries
//! fields this module does not know (`src`, `patch`, `pro`, `tags`, ...) and
//! the old UI, the overlay and the live tab read the same bytes, so a field
//! is only inserted when the JS inserts it and an existing key keeps its
//! position. [`apply`] therefore never rebuilds a build from typed fields.
//!
//! Layout: `view` holds the list, chip and tag models, `import` the text and
//! item-set import and export, `quick_pick` the popularity row selection and
//! the recommendation cache, `champions` the champion autocomplete and
//! `catalog` the item table the tab builds from the `get_item_db` response.

mod catalog;
mod champions;
mod import;
mod pro_load;
mod quick_pick;
mod view;

#[cfg(any(test, feature = "test-support"))]
pub use catalog::item_db_from_catalog;
pub use catalog::item_db_from_catalog_at;
pub use champions::{champion_by_name, filter_champions, locale_compare, ChampMatch};
#[cfg(any(test, feature = "test-support"))]
pub use import::{export_item_set, export_text};
pub use import::{parse_import, pro_import_ids, ImportOutcome};
pub use pro_load::{provider_diagnostic_text, ProLoad, ProView, Shown};
pub use quick_pick::{
    popular_items, popularity_rows, quick_pick_empty_key, quick_pick_label_key,
    recommendation_matches, recommendation_mode, PopularItem, PopularityRow, QuickPick,
    QuickPickContext, QuickPickStatus,
};
pub(crate) use view::neutral_source_key;
pub use view::{
    chip_views, grouped_number, origin_key, row_views, tag_chips, total_label, BuildEntry,
    BuildList, ChipView, RowState, RowView, TagChip,
};

use crate::build::BuildData;
use serde_json::{json, Map, Value};

/// Which way [`BuildAction::Step`] moves an item (the arrow buttons).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepDirection {
    Up,
    Down,
}

/// One edit of a champion's builds, as the old UI's handlers perform it. The
/// champion picks the container; a champion without one gets the `Build 1`
/// container the JS `scopeContainer` creates on first touch. Positions are
/// list positions of the active build.
#[derive(Debug, Clone, PartialEq)]
pub enum BuildAction {
    /// `+ Build`: appends an empty build and makes it active. A blank name
    /// (after trimming) cancels, like an empty prompt.
    New { champion: i64, name: String },
    /// Renames the active build; a blank name cancels.
    Rename { champion: i64, name: String },
    /// Removes the active build. The last build is cleared instead and
    /// loses everything but its name.
    Delete { champion: i64 },
    /// A chip click: the build becomes active and the exclusive favorite.
    Select { champion: i64, index: usize },
    /// `Active in Live & overlay`: the active build becomes the favorite.
    SetLive { champion: i64 },
    /// The chip star: sets the favorite, or clears it when it already is.
    ToggleFavorite { champion: i64, index: usize },
    /// Appends an item to the active build.
    AddItem { champion: i64, id: i64 },
    /// The `x` button: removes the item at `position`.
    Remove { champion: i64, position: usize },
    /// The include checkbox: toggles whether the position counts.
    ToggleItem { champion: i64, position: usize },
    /// Drag and drop: moves the item from one position to another.
    Move {
        champion: i64,
        from: usize,
        to: usize,
    },
    /// The arrow buttons: swaps the item with its neighbour.
    Step {
        champion: i64,
        position: usize,
        direction: StepDirection,
    },
    /// A tag chip; `add_only` is the custom-tag prompt, which never removes.
    ToggleTag {
        champion: i64,
        tag: String,
        add_only: bool,
    },
    /// Text or item-set import: replaces the items of the active build. No
    /// items cancels.
    ImportItems { champion: i64, ids: Vec<i64> },
    /// `Import top build` of the pro card: replaces the items of the active
    /// build, keeping its off positions. `name` is the pro's name; it only
    /// names a build when none is active.
    ImportPro {
        champion: i64,
        name: Option<String>,
        ids: Vec<i64>,
    },
    /// The pro card's `Favorit` button: saves the match as the build
    /// `Pro: <name>` (replacing one of that name) and makes it the exclusive
    /// favorite; pressing it again on the favorite clears the favorite. `pro`
    /// is the match's runes, spells, skill order and final build as the live
    /// tab reads them back; `asset_version` stamps the item snapshot.
    SaveProFavorite {
        champion: i64,
        name: Option<String>,
        ids: Vec<i64>,
        pro: Value,
        patch: Option<String>,
        asset_version: Option<String>,
    },
    /// "Save as build" of the champion page: the recommendation becomes the
    /// build `name` (replacing one of that name) and the active one. `src` is
    /// the provider as sent (`None` leaves the key out like an `undefined`
    /// does), `patch` the source patch stamp.
    Adopt {
        champion: i64,
        name: String,
        ids: Vec<i64>,
        src: Option<Value>,
        patch: Option<String>,
    },
}

impl BuildAction {
    /// Whether the old UI redraws the whole manager after this action
    /// (`renderManager()`): the build-level actions do; the item edits only
    /// redraw the build list (`renderBuild()`) and a tag only its row
    /// (`renderTags()`). A manager redraw also rebuilds the memoized pro list.
    /// A blank name of a new or renamed build ends the old handler before the
    /// redraw (`(prompt(…) || "").trim(); if (!name) return;`).
    pub fn redraws_manager(&self) -> bool {
        match self {
            Self::New { name, .. } | Self::Rename { name, .. } => !name
                .trim_matches(crate::context::is_js_whitespace)
                .is_empty(),
            Self::Delete { .. }
            | Self::Select { .. }
            | Self::SetLive { .. }
            | Self::ToggleFavorite { .. }
            | Self::ImportItems { .. }
            | Self::ImportPro { .. }
            | Self::SaveProFavorite { .. }
            | Self::Adopt { .. } => true,
            Self::AddItem { .. }
            | Self::Remove { .. }
            | Self::ToggleItem { .. }
            | Self::Move { .. }
            | Self::Step { .. }
            | Self::ToggleTag { .. } => false,
        }
    }

    fn champion(&self) -> i64 {
        match self {
            Self::New { champion, .. }
            | Self::Rename { champion, .. }
            | Self::Delete { champion }
            | Self::Select { champion, .. }
            | Self::SetLive { champion }
            | Self::ToggleFavorite { champion, .. }
            | Self::AddItem { champion, .. }
            | Self::Remove { champion, .. }
            | Self::ToggleItem { champion, .. }
            | Self::Move { champion, .. }
            | Self::Step { champion, .. }
            | Self::ToggleTag { champion, .. }
            | Self::ImportItems { champion, .. }
            | Self::ImportPro { champion, .. }
            | Self::SaveProFavorite { champion, .. }
            | Self::Adopt { champion, .. } => *champion,
        }
    }
}

/// Applies one action. An action the page refuses (no change, out-of-range
/// position, blank name) returns the document untouched, so the caller never
/// saves it; the container a refused action would have created is not kept.
pub fn apply(data: BuildData, action: BuildAction) -> BuildData {
    let Ok(Value::Object(mut root)) = serde_json::to_value(&data) else {
        return data;
    };
    let saved =
        container_mut(&mut root, action.champion()).is_some_and(|container| run(container, action));
    if !saved {
        return data;
    }
    serde_json::from_value(Value::Object(root)).unwrap_or(data)
}

/// The name `+ Build` proposes: `Build <n+1>`.
pub fn default_new_name(data: &BuildData, champion: i64) -> String {
    format!("Build {}", BuildList::of(data, champion).builds.len() + 1)
}

fn run(container: &mut Map<String, Value>, action: BuildAction) -> bool {
    match action {
        BuildAction::New { name, .. } => new_build(container, &name),
        BuildAction::Rename { name, .. } => rename(container, &name),
        BuildAction::Delete { .. } => delete(container),
        BuildAction::Select { index, .. } => {
            container.insert("active".to_owned(), json!(index));
            set_favorite(container, Some(index));
            true
        }
        BuildAction::SetLive { .. } => {
            let active = active_index(container).unwrap_or(0);
            set_favorite(container, Some(active));
            true
        }
        BuildAction::ToggleFavorite { index, .. } => {
            let current = favorite_index(container);
            set_favorite(container, (current != Some(index)).then_some(index));
            true
        }
        BuildAction::AddItem { id, .. } => with_active(container, |build| {
            items_mut(build).is_some_and(|items| {
                items.push(json!(id));
                true
            })
        }),
        BuildAction::Remove { position, .. } => remove_item(container, position),
        BuildAction::ToggleItem { position, .. } => with_active(container, |build| {
            let mut off = off_list(build);
            match off
                .iter()
                .position(|entry| as_index(entry) == Some(position))
            {
                Some(found) => {
                    off.remove(found);
                }
                None => off.push(json!(position)),
            }
            build.insert("off".to_owned(), Value::Array(off));
            true
        }),
        BuildAction::Move { from, to, .. } => move_item(container, from, to),
        BuildAction::Step {
            position,
            direction,
            ..
        } => step_item(container, position, direction),
        BuildAction::ToggleTag { tag, add_only, .. } => with_active(container, |build| {
            // `b.tags = b.tags || []`: the field exists afterwards either way.
            let mut tags = match build.get("tags") {
                Some(Value::Array(tags)) => tags.clone(),
                _ => Vec::new(),
            };
            let found = tags.iter().position(|entry| entry.as_str() == Some(&tag));
            match found {
                Some(found) if !add_only => {
                    tags.remove(found);
                }
                None => tags.push(json!(tag)),
                Some(_) => {}
            }
            build.insert("tags".to_owned(), Value::Array(tags));
            true
        }),
        BuildAction::ImportItems { ids, .. } => {
            !ids.is_empty()
                && with_active(container, |build| {
                    build.insert("items".to_owned(), json!(ids));
                    build.insert("off".to_owned(), json!([]));
                    build.insert("src".to_owned(), json!("Import"));
                    true
                })
        }
        BuildAction::ImportPro { name, ids, .. } => import_pro(container, name.as_deref(), ids),
        BuildAction::SaveProFavorite {
            name,
            ids,
            pro,
            patch,
            asset_version,
            ..
        } => save_pro_favorite(container, name.as_deref(), ids, pro, patch, asset_version),
        BuildAction::Adopt {
            name,
            ids,
            src,
            patch,
            ..
        } => adopt(container, name, ids, src, patch),
    }
}

/// `adoptBuild`'s write: `{ name, items, off: [], src, patch }` replaces the
/// build of that name or is appended, and becomes the active build.
fn adopt(
    container: &mut Map<String, Value>,
    name: String,
    ids: Vec<i64>,
    src: Option<Value>,
    patch: Option<String>,
) -> bool {
    if ids.is_empty() {
        return false;
    }
    let mut build = Map::new();
    build.insert("name".to_owned(), json!(name));
    build.insert("items".to_owned(), json!(ids));
    build.insert("off".to_owned(), json!([]));
    if let Some(src) = src {
        build.insert("src".to_owned(), src);
    }
    build.insert(
        "patch".to_owned(),
        patch
            .filter(|patch| !patch.is_empty())
            .map_or(Value::Null, Value::String),
    );
    let Some(index) = upsert_build(container, &name, Value::Object(build)) else {
        return false;
    };
    container.insert("active".to_owned(), json!(index));
    true
}

/// The name a pro build is saved under: `Pro: <name>`, or `Pro: Match`
/// without one.
fn pro_build_name(name: Option<&str>) -> String {
    format!(
        "Pro: {}",
        name.filter(|name| !name.is_empty()).unwrap_or("Match")
    )
}

/// Replaces the build called `name` or appends `build`; the index of the
/// written build.
fn upsert_build(container: &mut Map<String, Value>, name: &str, build: Value) -> Option<usize> {
    let builds = builds_mut(container)?;
    match builds
        .iter()
        .position(|entry| entry.get("name").and_then(Value::as_str) == Some(name))
    {
        Some(index) => {
            builds[index] = build;
            Some(index)
        }
        None => {
            builds.push(build);
            Some(builds.len() - 1)
        }
    }
}

/// Appends a build and makes it the active one.
fn append_build(container: &mut Map<String, Value>, build: Value) -> bool {
    let Some(builds) = builds_mut(container) else {
        return false;
    };
    builds.push(build);
    let last = builds.len() - 1;
    container.insert("active".to_owned(), json!(last));
    true
}

fn new_build(container: &mut Map<String, Value>, name: &str) -> bool {
    let name = name.trim_matches(crate::context::is_js_whitespace);
    if name.is_empty() {
        return false;
    }
    append_build(container, json!({ "name": name, "items": [], "off": [] }))
}

fn rename(container: &mut Map<String, Value>, name: &str) -> bool {
    let name = name.trim_matches(crate::context::is_js_whitespace);
    if name.is_empty() {
        return false;
    }
    with_active(container, |build| {
        build.insert("name".to_owned(), json!(name));
        true
    })
}

fn delete(container: &mut Map<String, Value>) -> bool {
    let active = active_index(container).unwrap_or(0);
    let Some(builds) = builds_mut(container) else {
        return false;
    };
    match builds.len() {
        0 => return false,
        // The last build is never deleted, only cleared down to its name.
        1 => {
            let name = builds[0].get("name").cloned().unwrap_or(Value::Null);
            builds[0] = json!({ "name": name, "items": [], "off": [] });
            return true;
        }
        len if active < len => {
            builds.remove(active);
        }
        _ => {}
    }
    container.insert("active".to_owned(), json!(active.saturating_sub(1)));
    true
}

fn remove_item(container: &mut Map<String, Value>, position: usize) -> bool {
    with_active(container, |build| {
        let Some(items) = items_mut(build) else {
            return false;
        };
        if position >= items.len() {
            return false;
        }
        items.remove(position);
        // Off positions behind the removed item shift down with it.
        remap_off(build, |index| match index {
            Some(index) if index == position => Some(None),
            Some(index) if index > position => Some(Some(index - 1)),
            _ => None,
        });
        true
    })
}

fn move_item(container: &mut Map<String, Value>, from: usize, to: usize) -> bool {
    with_active(container, |build| {
        let Some(items) = items_mut(build) else {
            return false;
        };
        if from == to || from >= items.len() || to >= items.len() {
            return false;
        }
        let item = items.remove(from);
        items.insert(to, item);
        remap_off(build, |index| match index {
            Some(index) if index == from => Some(Some(to)),
            Some(index) if from < to && index > from && index <= to => Some(Some(index - 1)),
            Some(index) if to < from && index >= to && index < from => Some(Some(index + 1)),
            _ => None,
        });
        true
    })
}

fn step_item(
    container: &mut Map<String, Value>,
    position: usize,
    direction: StepDirection,
) -> bool {
    let neighbour = match direction {
        StepDirection::Up => position.checked_sub(1),
        StepDirection::Down => position.checked_add(1),
    };
    let Some(neighbour) = neighbour else {
        return false;
    };
    with_active(container, |build| {
        let Some(items) = items_mut(build) else {
            return false;
        };
        if position >= items.len() || neighbour >= items.len() {
            return false;
        }
        items.swap(position, neighbour);
        // Both positions trade their off flag, which is a swap of the two
        // indices (`remapOff`).
        remap_off(build, |index| match index {
            Some(index) if index == position => Some(Some(neighbour)),
            Some(index) if index == neighbour => Some(Some(position)),
            _ => None,
        });
        true
    })
}

fn import_pro(container: &mut Map<String, Value>, name: Option<&str>, ids: Vec<i64>) -> bool {
    if ids.is_empty() {
        return false;
    }
    if active_index(container).is_some() {
        return with_active(container, |build| {
            build.insert("items".to_owned(), json!(ids));
            let source = match build.get("src") {
                Some(source) if truthy(source) => source.clone(),
                _ => json!("ProBuild"),
            };
            build.insert("src".to_owned(), source);
            true
        });
    }
    append_build(
        container,
        json!({
            "name": pro_build_name(name),
            "items": ids,
            "off": [],
            "src": "ProBuild",
        }),
    )
}

fn save_pro_favorite(
    container: &mut Map<String, Value>,
    name: Option<&str>,
    ids: Vec<i64>,
    pro: Value,
    patch: Option<String>,
    asset_version: Option<String>,
) -> bool {
    if ids.is_empty() {
        return false;
    }
    let name = pro_build_name(name);
    let existing = container
        .get("builds")
        .and_then(Value::as_array)
        .and_then(|builds| {
            builds
                .iter()
                .position(|build| build.get("name").and_then(Value::as_str) == Some(&name))
        });
    // The same pro build, already the favorite: the button deselects it.
    if existing.is_some() && existing == favorite_index(container) {
        set_favorite(container, None);
        return true;
    }
    let build = json!({
        "name": name,
        "items": ids,
        "off": [],
        "src": "ProBuild",
        "pro": pro,
        "patch": patch.filter(|patch| !patch.is_empty()),
        "assetVersion": asset_version.filter(|version| !version.is_empty()),
    });
    let Some(index) = upsert_build(container, &name, build) else {
        return false;
    };
    set_favorite(container, Some(index));
    true
}

/// `setFavorite`: exactly the build at `index` carries the flag (`false` on
/// every other one), and a set favorite becomes the active build.
fn set_favorite(container: &mut Map<String, Value>, index: Option<usize>) {
    if let Some(builds) = builds_mut(container) {
        for (position, build) in builds.iter_mut().enumerate() {
            if let Some(build) = build.as_object_mut() {
                build.insert("fav".to_owned(), Value::Bool(Some(position) == index));
            }
        }
    }
    if let Some(index) = index {
        container.insert("active".to_owned(), json!(index));
    }
}

pub(crate) fn favorite_index(container: &Map<String, Value>) -> Option<usize> {
    container
        .get("builds")?
        .as_array()?
        .iter()
        .position(|build| build.get("fav").is_some_and(truthy))
}

/// The name of the one empty build a fresh champion container starts with.
const DEFAULT_BUILD_NAME: &str = "Build 1";

/// The container of a champion, created on first touch like `scopeContainer`.
/// `None` only for a document without the `perChamp` object.
fn container_mut(root: &mut Map<String, Value>, champion: i64) -> Option<&mut Map<String, Value>> {
    let per_champ = root.get_mut("perChamp")?.as_object_mut()?;
    let key = champion.to_string();
    if !per_champ.get(&key).is_some_and(truthy) {
        per_champ.insert(
            key.clone(),
            json!({ "builds": [{ "name": DEFAULT_BUILD_NAME, "items": [], "off": [] }], "active": 0 }),
        );
        *per_champ = js_ordered(std::mem::take(per_champ));
    }
    per_champ.get_mut(&key)?.as_object_mut()
}

fn builds_mut(container: &mut Map<String, Value>) -> Option<&mut Vec<Value>> {
    container.get_mut("builds")?.as_array_mut()
}

fn active_index(container: &Map<String, Value>) -> Option<usize> {
    let index = as_index(container.get("active")?)?;
    (index < container.get("builds")?.as_array()?.len()).then_some(index)
}

/// Runs `edit` on the active build; `false` without one (the JS `if (!b)`).
fn with_active(
    container: &mut Map<String, Value>,
    edit: impl FnOnce(&mut Map<String, Value>) -> bool,
) -> bool {
    let Some(index) = active_index(container) else {
        return false;
    };
    container
        .get_mut("builds")
        .and_then(Value::as_array_mut)
        .and_then(|builds| builds.get_mut(index))
        .and_then(Value::as_object_mut)
        .is_some_and(edit)
}

fn items_mut(build: &mut Map<String, Value>) -> Option<&mut Vec<Value>> {
    build.get_mut("items")?.as_array_mut()
}

/// Rewrites the off positions of a build by `remap`: `None` keeps an entry
/// unchanged (including non-index entries), `Some(None)` drops it and
/// `Some(Some(index))` replaces it with that index.
fn remap_off(
    build: &mut Map<String, Value>,
    remap: impl Fn(Option<usize>) -> Option<Option<usize>>,
) {
    let off: Vec<Value> = off_list(build)
        .into_iter()
        .filter_map(|entry| match remap(as_index(&entry)) {
            None => Some(entry),
            Some(None) => None,
            Some(Some(index)) => Some(json!(index)),
        })
        .collect();
    build.insert("off".to_owned(), Value::Array(off));
}

/// `b.off || []` as a list.
fn off_list(build: &Map<String, Value>) -> Vec<Value> {
    match build.get("off") {
        Some(Value::Array(off)) => off.clone(),
        _ => Vec::new(),
    }
}

/// A non-negative integer JSON number as an index.
fn as_index(value: &Value) -> Option<usize> {
    if let Some(index) = value.as_u64() {
        return usize::try_from(index).ok();
    }
    let number = value.as_f64()?;
    (number >= 0.0 && number.fract() == 0.0).then_some(number as usize)
}

/// JS truthiness of a JSON value (`if (b.src)`, `b.off || []`).
pub(crate) use crate::js_value::truthy;

/// Whether a key is a canonical array index, which JS objects enumerate first
/// (ascending) before all other keys.
fn is_array_index(key: &str) -> bool {
    let canonical = key == "0" || (!key.starts_with('0') && !key.is_empty());
    canonical
        && key.bytes().all(|byte| byte.is_ascii_digit())
        && key
            .parse::<u64>()
            .is_ok_and(|index| index < u64::from(u32::MAX))
}

/// The key order `JSON.stringify` emits for an object that gained a key:
/// integer-like keys ascending, then the rest in insertion order. A champion
/// container added to `perChamp` lands where the JS object enumerates it.
pub fn js_ordered(map: Map<String, Value>) -> Map<String, Value> {
    let (mut indexed, named): (Vec<_>, Vec<_>) =
        map.into_iter().partition(|(key, _)| is_array_index(key));
    indexed.sort_by_key(|(key, _)| key.parse::<u64>().expect("an array index parses"));
    indexed.into_iter().chain(named).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The old handlers: `renderManager()` after the build-level actions,
    /// `renderBuild()` after an item edit, `renderTags()` after a tag.
    #[test]
    fn only_the_build_level_actions_redraw_the_manager() {
        let redraws = [
            BuildAction::New {
                champion: 1,
                name: "B".to_owned(),
            },
            BuildAction::Rename {
                champion: 1,
                name: "B".to_owned(),
            },
            BuildAction::Delete { champion: 1 },
            BuildAction::Select {
                champion: 1,
                index: 0,
            },
            BuildAction::SetLive { champion: 1 },
            BuildAction::ToggleFavorite {
                champion: 1,
                index: 0,
            },
            BuildAction::ImportItems {
                champion: 1,
                ids: vec![1],
            },
        ];
        for action in redraws {
            assert!(action.redraws_manager(), "{action:?}");
        }
        let edits = [
            BuildAction::AddItem { champion: 1, id: 1 },
            BuildAction::Remove {
                champion: 1,
                position: 0,
            },
            BuildAction::ToggleItem {
                champion: 1,
                position: 0,
            },
        ];
        for action in edits {
            assert!(!action.redraws_manager(), "{action:?}");
        }
    }

    /// The old handlers trim the prompt and return on a blank name before
    /// `renderManager()`; a valid name redraws even when nothing changes.
    #[test]
    fn a_blank_name_redraws_nothing() {
        for name in ["", "   ", "\t", "\u{feff}"] {
            for action in [
                BuildAction::New {
                    champion: 1,
                    name: name.to_owned(),
                },
                BuildAction::Rename {
                    champion: 1,
                    name: name.to_owned(),
                },
            ] {
                assert!(!action.redraws_manager(), "{action:?}");
            }
        }
        assert!(BuildAction::Rename {
            champion: 1,
            name: " Same ".to_owned()
        }
        .redraws_manager());
        // U+0085 is not ECMAScript whitespace, so the handler keeps it.
        assert!(BuildAction::New {
            champion: 1,
            name: "\u{85}".to_owned()
        }
        .redraws_manager());
    }

    fn data(text: &str) -> BuildData {
        serde_json::from_str(text).expect("a builds document")
    }

    const DOC: &str = concat!(
        r#"{"default":{"builds":[{"name":"Standard","items":[],"off":[]}],"active":0},"#,
        r#""perChamp":{"131":{"builds":[{"name":"A","items":[1,2,3],"off":[1]},"#,
        r#"{"name":"B","items":[4],"off":[],"fav":true}],"active":0}}}"#
    );

    fn champion_build(doc: &BuildData, index: usize) -> Value {
        serde_json::to_value(doc).expect("serializes")["perChamp"]["131"]["builds"][index].clone()
    }

    #[test]
    fn js_key_order_puts_array_indices_first() {
        let map: Map<String, Value> = [
            ("b", 1),
            ("131", 2),
            ("a", 3),
            ("15", 4),
            ("015", 5),
            ("4294967295", 6),
            ("0", 7),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_owned(), json!(value)))
        .collect();
        let keys: Vec<String> = js_ordered(map).keys().cloned().collect();
        // "015" has a leading zero and 4294967295 is no array index (2^32-1):
        // both stay named keys in insertion order.
        assert_eq!(keys, ["0", "15", "131", "b", "a", "015", "4294967295"]);
    }

    #[test]
    fn a_refused_action_returns_the_document_untouched() {
        let before = data(DOC);
        // The champion has no container: refusing must not keep the one the
        // lookup created.
        let after = apply(
            before.clone(),
            BuildAction::Move {
                champion: 7,
                from: 0,
                to: 0,
            },
        );
        assert_eq!(after, before);
        assert!(!after.to_json().contains(r#""7""#));
    }

    #[test]
    fn a_document_without_per_champ_is_left_alone() {
        let before = data(r#"{"default":{"builds":[],"active":0}}"#);
        let after = apply(
            before.clone(),
            BuildAction::AddItem {
                champion: 1,
                id: 3074,
            },
        );
        assert_eq!(after, before);
    }

    #[test]
    fn adding_an_item_appends_to_the_active_build() {
        let after = apply(
            data(DOC),
            BuildAction::AddItem {
                champion: 131,
                id: 3074,
            },
        );
        assert_eq!(champion_build(&after, 0)["items"], json!([1, 2, 3, 3074]));
        assert_eq!(champion_build(&after, 1)["items"], json!([4]));
    }

    #[test]
    fn the_last_build_is_cleared_not_deleted() {
        let before = data(
            r#"{"default":{"builds":[],"active":0},"perChamp":{"131":{"builds":[{"name":"Only","items":[1],"off":[0],"fav":true,"src":"Import"}],"active":0}}}"#,
        );
        let after = apply(before, BuildAction::Delete { champion: 131 });
        assert_eq!(
            champion_build(&after, 0),
            json!({ "name": "Only", "items": [], "off": [] })
        );
    }

    #[test]
    fn deleting_the_first_of_two_keeps_the_index_at_zero() {
        let after = apply(data(DOC), BuildAction::Delete { champion: 131 });
        let value = serde_json::to_value(&after).expect("serializes");
        assert_eq!(value["perChamp"]["131"]["active"], json!(0));
        assert_eq!(champion_build(&after, 0)["name"], json!("B"));
    }

    #[test]
    fn a_new_build_becomes_active_and_trims_its_name() {
        let after = apply(
            data(DOC),
            BuildAction::New {
                champion: 131,
                name: "  Fresh \t".to_owned(),
            },
        );
        let value = serde_json::to_value(&after).expect("serializes");
        assert_eq!(value["perChamp"]["131"]["active"], json!(2));
        assert_eq!(champion_build(&after, 2)["name"], json!("Fresh"));
    }

    #[test]
    fn blank_names_cancel_new_and_rename() {
        for name in ["", "   ", "\u{a0}\u{feff}"] {
            for action in [
                BuildAction::New {
                    champion: 131,
                    name: name.to_owned(),
                },
                BuildAction::Rename {
                    champion: 131,
                    name: name.to_owned(),
                },
            ] {
                assert_eq!(apply(data(DOC), action), data(DOC), "name {name:?}");
            }
        }
    }

    #[test]
    fn rename_keeps_the_key_position() {
        let after = apply(
            data(DOC),
            BuildAction::Rename {
                champion: 131,
                name: "Z".to_owned(),
            },
        );
        assert!(after
            .to_json()
            .contains(r#"{"name":"Z","items":[1,2,3],"off":[1]}"#));
    }

    #[test]
    fn selecting_a_build_makes_it_the_exclusive_favorite() {
        let after = apply(
            data(DOC),
            BuildAction::Select {
                champion: 131,
                index: 0,
            },
        );
        assert_eq!(champion_build(&after, 0)["fav"], json!(true));
        assert_eq!(champion_build(&after, 1)["fav"], json!(false));
    }

    #[test]
    fn the_star_clears_a_favorite_without_moving_active() {
        let after = apply(
            data(DOC),
            BuildAction::ToggleFavorite {
                champion: 131,
                index: 1,
            },
        );
        let value = serde_json::to_value(&after).expect("serializes");
        assert_eq!(value["perChamp"]["131"]["active"], json!(0));
        assert_eq!(champion_build(&after, 1)["fav"], json!(false));
        assert_eq!(champion_build(&after, 0)["fav"], json!(false));
    }

    #[test]
    fn set_live_marks_the_active_build() {
        let after = apply(data(DOC), BuildAction::SetLive { champion: 131 });
        assert_eq!(champion_build(&after, 0)["fav"], json!(true));
        assert_eq!(champion_build(&after, 1)["fav"], json!(false));
    }

    #[test]
    fn moving_remaps_the_off_positions() {
        let doc = data(
            r#"{"default":{"builds":[],"active":0},"perChamp":{"131":{"builds":[{"name":"A","items":[10,11,12,13],"off":[0,1,3]}],"active":0}}}"#,
        );
        let after = apply(
            doc,
            BuildAction::Move {
                champion: 131,
                from: 0,
                to: 3,
            },
        );
        let build = champion_build(&after, 0);
        assert_eq!(build["items"], json!([11, 12, 13, 10]));
        assert_eq!(build["off"], json!([3, 0, 2]));
    }

    #[test]
    fn stepping_swaps_the_off_flags_of_both_positions() {
        let doc = data(
            r#"{"default":{"builds":[],"active":0},"perChamp":{"131":{"builds":[{"name":"A","items":[10,11,12],"off":[0]}],"active":0}}}"#,
        );
        let after = apply(
            doc,
            BuildAction::Step {
                champion: 131,
                position: 0,
                direction: StepDirection::Down,
            },
        );
        let build = champion_build(&after, 0);
        assert_eq!(build["items"], json!([11, 10, 12]));
        assert_eq!(build["off"], json!([1]));
    }

    #[test]
    fn stepping_past_either_end_is_refused() {
        for (position, direction) in [(0, StepDirection::Up), (2, StepDirection::Down)] {
            let doc = data(DOC);
            let after = apply(
                doc.clone(),
                BuildAction::Step {
                    champion: 131,
                    position,
                    direction,
                },
            );
            assert_eq!(after, doc);
        }
    }

    #[test]
    fn removing_an_item_shifts_the_off_positions_behind_it() {
        let doc = data(
            r#"{"default":{"builds":[],"active":0},"perChamp":{"131":{"builds":[{"name":"A","items":[10,11,12,13],"off":[1,3]}],"active":0}}}"#,
        );
        let after = apply(
            doc,
            BuildAction::Remove {
                champion: 131,
                position: 1,
            },
        );
        let build = champion_build(&after, 0);
        assert_eq!(build["items"], json!([10, 12, 13]));
        assert_eq!(build["off"], json!([2]));
    }

    #[test]
    fn the_include_checkbox_toggles_one_position() {
        let once = apply(
            data(DOC),
            BuildAction::ToggleItem {
                champion: 131,
                position: 2,
            },
        );
        assert_eq!(champion_build(&once, 0)["off"], json!([1, 2]));
        let twice = apply(
            once,
            BuildAction::ToggleItem {
                champion: 131,
                position: 2,
            },
        );
        assert_eq!(champion_build(&twice, 0)["off"], json!([1]));
    }

    #[test]
    fn tags_toggle_and_custom_tags_only_add() {
        let on = apply(
            data(DOC),
            BuildAction::ToggleTag {
                champion: 131,
                tag: "Flex".to_owned(),
                add_only: false,
            },
        );
        assert_eq!(champion_build(&on, 0)["tags"], json!(["Flex"]));
        let still_on = apply(
            on.clone(),
            BuildAction::ToggleTag {
                champion: 131,
                tag: "Flex".to_owned(),
                add_only: true,
            },
        );
        assert_eq!(champion_build(&still_on, 0)["tags"], json!(["Flex"]));
        let off = apply(
            on,
            BuildAction::ToggleTag {
                champion: 131,
                tag: "Flex".to_owned(),
                add_only: false,
            },
        );
        assert_eq!(champion_build(&off, 0)["tags"], json!([]));
    }

    #[test]
    fn an_import_replaces_the_items_and_drops_the_off_positions() {
        let after = apply(
            data(DOC),
            BuildAction::ImportItems {
                champion: 131,
                ids: vec![7, 8],
            },
        );
        let build = champion_build(&after, 0);
        assert_eq!(build["items"], json!([7, 8]));
        assert_eq!(build["off"], json!([]));
        assert_eq!(build["src"], json!("Import"));
    }

    #[test]
    fn an_import_without_items_is_refused() {
        let doc = data(DOC);
        let after = apply(
            doc.clone(),
            BuildAction::ImportItems {
                champion: 131,
                ids: Vec::new(),
            },
        );
        assert_eq!(after, doc);
    }

    #[test]
    fn a_pro_import_keeps_off_and_an_existing_source() {
        let doc = data(
            r#"{"default":{"builds":[],"active":0},"perChamp":{"131":{"builds":[{"name":"A","items":[1],"off":[0],"src":"opgg"}],"active":0}}}"#,
        );
        let after = apply(
            doc,
            BuildAction::ImportPro {
                champion: 131,
                name: Some("Faker".to_owned()),
                ids: vec![5, 6],
            },
        );
        let build = champion_build(&after, 0);
        assert_eq!(build["items"], json!([5, 6]));
        assert_eq!(build["off"], json!([0]));
        assert_eq!(build["src"], json!("opgg"));
    }

    #[test]
    fn a_pro_import_without_an_active_build_names_a_new_one() {
        let doc = data(
            r#"{"default":{"builds":[],"active":0},"perChamp":{"131":{"builds":[],"active":0}}}"#,
        );
        let after = apply(
            doc,
            BuildAction::ImportPro {
                champion: 131,
                name: None,
                ids: vec![5],
            },
        );
        assert_eq!(
            champion_build(&after, 0),
            json!({ "name": "Pro: Match", "items": [5], "off": [], "src": "ProBuild" })
        );
    }

    #[test]
    fn the_proposed_name_counts_the_existing_builds() {
        assert_eq!(default_new_name(&data(DOC), 131), "Build 3");
        // A champion without a container proposes the second build.
        assert_eq!(default_new_name(&data(DOC), 7), "Build 2");
    }

    #[test]
    fn a_new_champion_container_lands_in_js_key_order() {
        let after = apply(
            data(DOC),
            BuildAction::New {
                champion: 7,
                name: "First".to_owned(),
            },
        );
        let text = after.to_json();
        let at = |needle: &str| text.find(needle).expect("key present");
        assert!(
            at(r#""7":{"#) < at(r#""131":{"#),
            "integer-like keys list ascending: {text}"
        );
    }
}
