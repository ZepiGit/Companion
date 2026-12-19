//! Gold and build target maths, ported from `LolData` in `ui/shared.js`
//! (`effectiveBuild`, `remainingBuildTargets`, `cycleBuildTarget`,
//! `componentDiscount`, `creditTree`, `nextTargets`, `netCost`,
//! `componentGoldRows`).
//!
//! Two different meanings of "owned" live here and must not be mixed, which is
//! why the source keeps them in separate functions:
//!
//! * Progress (`creditTree`, `nextTargets`, `remainingBuildTargets`,
//!   `cycleBuildTarget`): owning a finished item completes its component steps,
//!   because crafting consumes the components.
//! * Price (`componentDiscount`, `netCost`, `componentGoldRows`): the shop
//!   discounts only components physically in the inventory. A component built
//!   into another finished item has to be bought again.
//!
//! `builds_v2` is stored and read back byte for byte. This module decides
//! nothing about when a build is saved; it only parses and formats the
//! document.

use crate::items::{ItemContext, ItemDb};
use crate::js_value::JsNumber;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
#[cfg(any(test, feature = "test-support"))]
use std::fmt;

/// The `builds_v2` document, held as the JSON object the JS stored.
///
/// Parsing into typed fields and serializing them back would rebuild the
/// keys the JS object keeps in insertion order. The boundary of this module
/// is that the document stays byte-identical, so it is kept as the parsed
/// object (the crate's `Map` keeps insertion order) instead of being rebuilt.
/// The product accepts any JSON object here; the shape check of
/// [`BuildData::parse`] is test support. Readers borrow the scopes from this
/// object when they need the fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct BuildData {
    object: Map<String, Value>,
}

impl BuildData {
    /// Checks the document against the `builds_v2` shape and returns it.
    ///
    /// The shape: `{ default, perChamp }`, each container `{ builds, active }`
    /// with `active` an integer, each build `{ name, items, off }` and an
    /// optional boolean `fav`. `items` and `off` hold integers. Anything else
    /// is corrupt. Key order is not touched.
    // Replay/test support kept out of the shipped build.
    #[cfg(any(test, feature = "test-support"))]
    pub fn parse(text: &str) -> Result<Self, BuildError> {
        let value: Value = serde_json::from_str(text).map_err(|_| BuildError::NotJson)?;
        let object = value
            .as_object()
            .cloned()
            .ok_or_else(|| BuildError::Corrupt("root".to_owned()))?;
        check_container(
            object
                .get("default")
                .ok_or_else(|| BuildError::Corrupt("default".to_owned()))?,
        )?;
        let champs = object
            .get("perChamp")
            .and_then(Value::as_object)
            .ok_or_else(|| BuildError::Corrupt("perChamp".to_owned()))?;
        for container in champs.values() {
            check_container(container)?;
        }
        Ok(Self { object })
    }

    /// The document as the JSON text the JS wrote: the same keys, the same
    /// order, no extra space.
    // Replay/test support kept out of the shipped build.
    #[cfg(any(test, feature = "test-support"))]
    pub fn to_json(&self) -> String {
        serde_json::to_string(&Value::Object(self.object.clone())).expect("map serializes")
    }

    /// A copy of the document's object, for an edit that may be refused.
    pub(crate) fn object_copy(&self) -> Map<String, Value> {
        self.object.clone()
    }

    /// The document an edited object becomes.
    pub(crate) fn from_object(object: Map<String, Value>) -> Self {
        Self { object }
    }

    /// The container of one champion (`perChamp[<id>]`) when the stored
    /// document carries a truthy one, borrowed instead of copied.
    pub(crate) fn per_champ_container(&self, champion: i64) -> Option<&Value> {
        self.object
            .get("perChamp")?
            .get(champion.to_string())
            .filter(|container| crate::js_value::truthy(container))
    }
}

/// A container is `{ builds: [build], active: integer }`.
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
fn check_container(value: &Value) -> Result<(), BuildError> {
    let container = value
        .as_object()
        .ok_or_else(|| BuildError::Corrupt("container".to_owned()))?;
    let builds = container
        .get("builds")
        .and_then(Value::as_array)
        .ok_or_else(|| BuildError::Corrupt("builds".to_owned()))?;
    for build in builds {
        check_build(build)?;
    }
    let active = container
        .get("active")
        .ok_or_else(|| BuildError::Corrupt("active".to_owned()))?;
    if !active.is_i64() {
        return Err(BuildError::Corrupt("active".to_owned()));
    }
    Ok(())
}

/// A build is `{ name: string, items: [integer], off: [integer], fav?: bool }`.
#[cfg(any(test, feature = "test-support"))]
fn check_build(value: &Value) -> Result<(), BuildError> {
    let build = value
        .as_object()
        .ok_or_else(|| BuildError::Corrupt("build".to_owned()))?;
    if !build.get("name").is_some_and(Value::is_string) {
        return Err(BuildError::Corrupt("name".to_owned()));
    }
    for key in ["items", "off"] {
        let list = build
            .get(key)
            .and_then(Value::as_array)
            .ok_or_else(|| BuildError::Corrupt(key.to_owned()))?;
        if list.iter().any(|entry| !entry.is_i64()) {
            return Err(BuildError::Corrupt(key.to_owned()));
        }
    }
    if let Some(fav) = build.get("fav") {
        if !fav.is_boolean() {
            return Err(BuildError::Corrupt("fav".to_owned()));
        }
    }
    Ok(())
}

/// Why a `builds_v2` document was refused. The stored text is left untouched
/// by the parser; dropping it is the caller's decision, as in the JS.
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildError {
    /// The text is not JSON.
    NotJson,
    /// A field has a shape the document never has (named in the message).
    Corrupt(String),
}

#[cfg(any(test, feature = "test-support"))]
impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotJson => f.write_str("builds_v2 ist kein JSON"),
            Self::Corrupt(field) => write!(f, "builds_v2: Feld {field} hat die falsche Form"),
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
impl std::error::Error for BuildError {}

/// The next open buy and the next finished item. `final` equals `step` when
/// the next step is itself a finished item, and both are absent when the build
/// is complete. JSON keys are `step` and `final`, as in the JS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct NextTargets {
    pub step: Option<i64>,
    #[serde(rename = "final")]
    pub final_: Option<i64>,
}

/// One component row of the live gold card. `gold` is the component's price,
/// `cost` what is left to pay after owned sub-components, `gold_before` the
/// purse this row was priced against and `missing` what the purse lacks for
/// `cost`. Prices are whole numbers, but the purse is a double (the Live
/// Client reports gold with a fraction), so the two purse-derived fields are
/// `f64`: a bar and a rounded shortfall computed from a truncated purse would
/// differ from the JS.
#[derive(Debug, Clone, PartialEq)]
pub struct GoldRow {
    pub id: i64,
    pub name: String,
    pub gold: i64,
    pub cost: i64,
    pub owned: bool,
    pub affordable: bool,
    pub missing: f64,
    pub gold_before: f64,
}

impl Serialize for GoldRow {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // Insertion order is the JS order. serde_json's Map sorts keys, so the
        // row is written field by field instead.
        use serde::ser::SerializeStruct;
        let mut row = serializer.serialize_struct("GoldRow", 8)?;
        row.serialize_field("id", &self.id)?;
        row.serialize_field("name", &self.name)?;
        row.serialize_field("gold", &self.gold)?;
        row.serialize_field("cost", &self.cost)?;
        row.serialize_field("owned", &self.owned)?;
        row.serialize_field("affordable", &self.affordable)?;
        row.serialize_field("missing", &JsNumber(self.missing))?;
        row.serialize_field("goldBefore", &JsNumber(self.gold_before))?;
        row.end()
    }
}

/// Reads and writes `builds_v2` and `skips_v1` through a key-value map, the
/// way `LolData` uses `AppStorage`. The map is the storage; this type only
/// borrows it.
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
pub struct BuildStore<'a> {
    memory: &'a mut BTreeMap<String, String>,
}

#[cfg(any(test, feature = "test-support"))]
impl<'a> BuildStore<'a> {
    pub fn new(memory: &'a mut BTreeMap<String, String>) -> Self {
        Self { memory }
    }

    /// The stored `builds_v2` text, unchanged.
    pub fn builds_raw(&self) -> Option<&str> {
        self.memory.get("builds_v2").map(String::as_str)
    }

    /// Parses `builds_v2`. A corrupt value is removed and reported, like the
    /// JS `readJSON`, which deletes the key and falls back.
    pub fn builds(&mut self) -> Result<BuildData, BuildError> {
        let Some(text) = self.memory.get("builds_v2").cloned() else {
            return Err(BuildError::Corrupt("missing".to_owned()));
        };
        match BuildData::parse(&text) {
            Ok(data) => Ok(data),
            Err(error) => {
                self.memory.remove("builds_v2");
                Err(error)
            }
        }
    }

    /// Stores the document in the compact form, the same bytes `JSON.stringify`
    /// produces for this shape.
    pub fn save_builds(&mut self, data: &BuildData) {
        self.memory.insert("builds_v2".to_owned(), data.to_json());
    }
}

/// Consumes one counted copy of `id`, if any remain. Every progress and
/// price walk spends owned copies this way, so a copy discounts one use.
pub(crate) fn take_one(counts: &mut BTreeMap<i64, i64>, id: i64) -> bool {
    let left = counts.entry(id).or_default();
    if *left > 0 {
        *left -= 1;
        true
    } else {
        false
    }
}

/// How many of each id the inventory holds. The JS object and this map count
/// the same thing; the map only drops the string keys.
pub fn owned_counts(owned_ids: &[i64]) -> BTreeMap<i64, i64> {
    let mut counts = BTreeMap::new();
    for id in owned_ids {
        *counts.entry(*id).or_default() += 1;
    }
    counts
}

/// ui/shared.js:853 `effectiveBuild`. Each skip consumes exactly one matching
/// entry, so two identical items need two skips. Skips name item ids, not
/// positions.
pub fn effective_build(build: &[i64], skips: &[i64]) -> Vec<i64> {
    let mut counts = owned_counts(skips);
    let mut result = Vec::new();
    for id in build {
        if !take_one(&mut counts, *id) {
            result.push(*id);
        }
    }
    result
}

/// How many recipe edges one walk of [`credit_tree`] or [`component_discount`]
/// follows. The JS walks trust the table to be a shallow tree. Here the `from`
/// lists are Data Dragon's as delivered: nothing rules out an item that lists
/// itself, two items that list each other, or a chain as long as the table,
/// and recursing over one of those until the stack overflows aborts the
/// process. A live recipe tree has about a dozen edges, so the budget never
/// ends a walk over real data. One count bounds depth and work alike.
const MAX_RECIPE_STEPS: usize = 256;

/// ui/shared.js:1235 `creditTree`. Credits the recipe tree of a finished item
/// into `counts`, not the item itself: crafting consumed its components, so
/// their steps count as done. An unknown id credits nothing. The walk ends
/// after [`MAX_RECIPE_STEPS`] edges.
pub fn credit_tree(db: &ItemDb, id: i64, counts: &mut BTreeMap<i64, i64>) {
    let mut steps = MAX_RECIPE_STEPS;
    credit_tree_within(db, id, counts, &mut steps);
}

fn credit_tree_within(db: &ItemDb, id: i64, counts: &mut BTreeMap<i64, i64>, steps: &mut usize) {
    let Some(item) = db.item(id) else {
        return;
    };
    for component in &item.from {
        if *steps == 0 {
            return;
        }
        *steps -= 1;
        *counts.entry(*component).or_default() += 1;
        credit_tree_within(db, *component, counts, steps);
    }
}

/// ui/shared.js:1220 `componentDiscount`. The gold value of components already
/// owned somewhere in the recipe tree. Each owned copy counts once, and the
/// count is consumed, so the same copy cannot discount a second recipe. The
/// walk ends after [`MAX_RECIPE_STEPS`] edges.
pub fn component_discount(db: &ItemDb, item_id: i64, owned: &mut BTreeMap<i64, i64>) -> i64 {
    let mut steps = MAX_RECIPE_STEPS;
    component_discount_within(db, item_id, owned, &mut steps)
}

fn component_discount_within(
    db: &ItemDb,
    item_id: i64,
    owned: &mut BTreeMap<i64, i64>,
    steps: &mut usize,
) -> i64 {
    let Some(item) = db.item(item_id) else {
        return 0;
    };
    let mut sum = 0;
    for component_id in &item.from {
        if *steps == 0 {
            break;
        }
        *steps -= 1;
        if take_one(owned, *component_id) {
            sum += db
                .item(*component_id)
                .map(|component| component.gold)
                .unwrap_or(0);
        } else {
            sum += component_discount_within(db, *component_id, owned, steps);
        }
    }
    sum
}

/// ui/shared.js:1248 `nextTargets`. The next open buy (which may be a
/// component) and the next finished item. Owning a finished item completes its
/// component steps through [`credit_tree`]. An item that cannot be priced is
/// skipped, as if it were not in the build.
pub fn next_targets(
    db: &ItemDb,
    build: &[i64],
    owned_ids: &[i64],
    context: Option<&ItemContext>,
) -> NextTargets {
    let mut step = None;
    let mut final_ = None;
    for id in open_build_entries(db, build, owned_ids, context) {
        if step.is_none() {
            step = Some(id);
        }
        if db.item(id).is_some_and(|item| item.is_final) {
            final_ = Some(id);
            break;
        }
    }
    NextTargets { step, final_ }
}

/// The open build entries in saved order: priceable entries the inventory
/// (with finished items credited) has not completed, duplicates kept.
fn open_build_entries(
    db: &ItemDb,
    build: &[i64],
    owned_ids: &[i64],
    context: Option<&ItemContext>,
) -> Vec<i64> {
    let mut counts = progress_counts(db, owned_ids);
    let mut open = Vec::new();
    for id in build {
        if !db.can_price_item(*id, context) {
            continue;
        }
        if take_one(&mut counts, *id) {
            continue;
        }
        open.push(*id);
    }
    open
}

/// ui/shared.js:1090 `remainingBuildTargets`. The open, priceable entries in
/// saved order. Completed items credit their components, and a repeated id is
/// listed once.
pub fn remaining_build_targets(
    db: &ItemDb,
    build: &[i64],
    owned_ids: &[i64],
    context: Option<&ItemContext>,
) -> Vec<i64> {
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for id in open_build_entries(db, build, owned_ids, context) {
        if !seen.contains(&id) {
            seen.push(id);
            out.push(id);
        }
    }
    out
}

/// ui/shared.js:1112 `cycleBuildTarget`. Moves the manual target one step
/// through the open entries. `direction < 0` goes backward, everything else
/// forward. With no open entry the result is `None`; a current target that is
/// not among them starts at the last entry when going backward and the first
/// otherwise.
pub fn cycle_build_target(
    db: &ItemDb,
    build: &[i64],
    owned_ids: &[i64],
    current: Option<i64>,
    direction: i64,
    context: Option<&ItemContext>,
) -> Option<i64> {
    let targets = remaining_build_targets(db, build, owned_ids, context);
    if targets.is_empty() {
        return None;
    }
    let step: i64 = if direction < 0 { -1 } else { 1 };
    let index = current.and_then(|id| targets.iter().position(|target| *target == id));
    let Some(index) = index else {
        return Some(if step < 0 {
            targets[targets.len() - 1]
        } else {
            targets[0]
        });
    };
    let len = targets.len() as i64;
    let next = (index as i64 + step).rem_euclid(len) as usize;
    Some(targets[next])
}

/// ui/shared.js:1273 `netCost`. The item's price minus its physically owned
/// components. Deliberately does not credit finished items: a component built
/// into another item is gone from the inventory and costs again. An item that
/// cannot be priced (an offer, a transformation) yields `None`; an unknown id
/// yields 0, because the JS reads a missing price as 0.
pub fn net_cost(
    db: &ItemDb,
    item_id: i64,
    owned_ids: &[i64],
    context: Option<&ItemContext>,
) -> Option<i64> {
    if db.item(item_id).is_some() && !db.can_price_item(item_id, context) {
        return None;
    }
    let price = db.item(item_id).map(|item| item.gold).unwrap_or(0);
    let mut owned = owned_counts(owned_ids);
    Some(price - component_discount(db, item_id, &mut owned))
}

/// ui/shared.js:1286 `componentGoldRows`. The direct components of the target,
/// cheapest net cost first, each priced against what is left of the purse
/// after the cheaper ones. `gold` is the purse; `None`, a negative number and
/// a non-number all start from an empty one (the JS `Math.max(0, Number(gold)
/// || 0)`). An unpriceable target has no rows.
pub fn component_gold_rows(
    db: &ItemDb,
    target_id: i64,
    owned_ids: &[i64],
    gold: Option<f64>,
    context: Option<&ItemContext>,
) -> Vec<GoldRow> {
    if !db.can_price_item(target_id, context) {
        return Vec::new();
    }
    let Some(target) = db.item(target_id) else {
        return Vec::new();
    };
    // The purse stays a double all the way: prices are whole, but what is left
    // after buying a cheaper component keeps the fraction of the live gold, and
    // the bar and the rounded shortfall of the row read it.
    // `Math.max(0, Number(gold) || 0)`: NaN and negative gold start empty, a
    // positive infinity stays (every row is affordable), as in the JS.
    let start = gold
        .map(|value| if value.is_nan() { 0.0 } else { value.max(0.0) })
        .unwrap_or(0.0);
    let mut owned = owned_counts(owned_ids);
    let mut components: Vec<i64> = target.from.clone();
    // Stable: equal net costs keep the recipe order, as `Array#sort` does.
    // The sort key ignores the context: the JS sorts with `this.netCost(a,
    // ownedIds)` (ui/shared.js:1295), i.e. the historical price rules, while
    // only the rows below are priced against the context.
    components.sort_by_key(|id| net_cost(db, *id, owned_ids, None).unwrap_or(0));
    let mut purse = start;
    let mut rows = Vec::new();
    for id in components {
        let Some(component) = db.item(id) else {
            continue;
        };
        if !db.can_price_item(id, context) {
            continue;
        }
        let already_owned = take_one(&mut owned, id);
        // One owned sub-component discounts one recipe. The count is consumed
        // inside component_discount, so a sibling recipe pays full price.
        let cost = if already_owned {
            0
        } else {
            (component.gold - component_discount(db, id, &mut owned)).max(0)
        };
        let affordable = already_owned || purse >= cost as f64;
        let missing = if affordable {
            0.0
        } else {
            (cost as f64 - purse).max(0.0)
        };
        let gold_before = purse;
        if !already_owned && affordable {
            purse -= cost as f64;
        }
        rows.push(GoldRow {
            id,
            name: component.name.clone(),
            // The JS shows the raw price, falling back to the cost when the
            // price is missing. Items here always carry a price.
            gold: component.gold,
            cost,
            owned: already_owned,
            affordable,
            missing,
            gold_before,
        });
    }
    rows
}

/// The progress view of an inventory: the owned ids plus every component their
/// recipes consumed.
pub(crate) fn progress_counts(db: &ItemDb, owned_ids: &[i64]) -> BTreeMap<i64, i64> {
    let mut counts = owned_counts(owned_ids);
    for id in owned_ids {
        credit_tree(db, *id, &mut counts);
    }
    counts
}
