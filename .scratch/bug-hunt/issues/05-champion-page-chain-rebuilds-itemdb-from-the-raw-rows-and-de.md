# 05 — Champion-page chain rebuilds `ItemDb` from the raw rows and deep-clones `Assets` many times on every champion pick
Status: resolved
Severity: medium
Kind: perf
Confidence: confirmed (traced)
Slice: AppPages
Type: task

- Location: crates/companion-app/src/champs/detail/mod.rs:126-130, 142, 293-300, 334-349, 459-472, 492-503; champs/trends/mod.rs:189-205, 214-215, 306; builds/mod.rs:189-208 (with companion-core builds_model/catalog.rs:61-66)
- What: `item_db(state)` is not memoized. Each call runs `item_db_of`, which clones the champion-slug map and runs `item_db_from_catalog_at` over `item_rows`. For every row that has `acquisition`, that function does `serde_json::from_value::<Item>(row.clone())`, a full clone plus deserialize of the whole item table. The chain also calls `static_data.state.peek().assets()` (a deep clone of every catalog) at many points:
  - `settle_meta` clones the catalog just to look up one champion.
  - `TrendsHandle::sync` calls `Self::champs(state)` (one `assets()` clone) and then `run` calls it again (mod.rs:306 and 215).
  - `with_page_inputs`, `settle_items` and `spawn_syn` each take another `assets()` plus an `item_db`.
  - `with_inputs` clones the entire `PrefStore` (mod.rs:142) only to read the `recElem_*` keys.

  One pick through `DetailColumn → select` adds up to at least 8 full catalog clones and 3 `ItemDb` rebuilds. A mode switch (`mode_changed` = reload plus `apply_visibility`) and each customize-toggle click repeat part of this. The Builds tab already memoizes the same table (`use_item_db`); this chain does not use it.
- Trigger: picking a champion in the search, quick pick or tier list, a lane tab, a rank or region change, or a mode change.
- Fix sketch: hold one `Rc<ItemDb>` and one `Rc<Assets>` per completed load (for example in `StaticDataState` next to `items_loaded`, or a shared memo) and hand out clones. Have `sync` pass the champion map it already built into `run`, and borrow the prefs in `with_inputs` instead of cloning them.

## Comments

- 2026-12-03 — fixed: Champion chain uses the shared ItemDb/Assets, borrows prefs, trends sync passes its champ map on.
