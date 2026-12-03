# 04 — Profile tab copies the whole static catalog once per component, so up to 100 copies per match list
Status: resolved
Severity: medium
Kind: perf
Confidence: confirmed (traced)
Slice: AppPages
Type: task

- Location: crates/companion-app/src/profile/mod.rs:100-103, profile/history/row.rs:69, profile/history/mod.rs:187-188 and 202-221, data/static_data.rs:546-559
- What: `use_snapshot_assets()` runs `use_hook(move || Rc::new(live.peek().clone()))`. `Assets` holds full `BTreeMap`s of items (each with `maps`, `from` and `tags`), champions (each with an `abilities` map), runes, spells and rune trees, so every mount deep-clones the whole catalog. `MatchEntry` (row.rs:69) calls it once per row, and `MatchesSection` renders up to `HISTORY_LIMIT` = 100 rows. The section sits under `Remount { epoch: generation }`, so every new list remounts all rows: up to about 100 full catalog clones plus thousands of small allocations. The `AssetsMemo` doc at mod.rs:84-88 says "so the catalog is not cloned per component", which is exactly what happens. `ChampionPool`, `Recap`, the detail panels and teammates make further copies, and `collection.rs:68` `fresh_assets` makes one more per search keystroke or chip click.
- Trigger: production `TabPanels` keeps every tab mounted (router.rs:251-262). So a `match-history` event after each game, a history sync, or a queue-filter change rebuilds the list and remounts 100 `MatchEntry`, even while the user is on the Live tab.
- Fix sketch: make `AssetsMemo` a `Memo<Rc<Assets>>` (or keep an `Rc<Assets>` in `StaticDataState`, rebuilt once per completed load). The snapshot then becomes `Rc::clone`, which keeps the "catalog as of mount" behaviour without the copy.

## Comments

- 2026-12-03 — fixed: SharedCatalogs holds Rc<Assets> + lazy Rc<ItemDb>; use_snapshot_assets is an Rc clone. Test the_surfaces_share_one_catalog_until_a_write_changes_it.
