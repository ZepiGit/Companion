# 30 — Whole-store subscriptions and per-render clones in the Builds and Champs tabs
Status: resolved
Severity: low
Kind: perf
Confidence: confirmed (traced)
Slice: AppPages
Type: task

- Location: crates/companion-app/src/builds/mod.rs:240-244; builds/search.rs:54-56; champs/quick_pick.rs:131-149 and 97-112
- What:
  - The `BuildsCtx.data` memo calls `store_builds::current`, which takes `prefs.read()`. Any write to any key, plus each echo that `apply_remote_change` turns into a `prefs.write()`, re-parses `builds_v2` twice (string to `Value` to `BuildData`) and deep-compares it.
  - `ItemSearch` runs `ctx.quick.read().clone()` on every render, which copies the cached full `fetch_recommendations` JSON on each keystroke in `#item-search`, and recomputes `popularity_rows`.
  - `QuickPick` reads the whole prefs store and, with the panel open, `tiles_of` does `champs.iter().find` per id. That is O(n²) over about 170 champions plus 170 icon URL formats and a clone of the champion list, rerun on every pref write.

  All tabs stay mounted, so this runs even when the tabs are hidden.
- Trigger: any pref write (champion select, live-draft writes, overlay settings, favorites), or typing in the Builds item search.
- Fix sketch: make the memos depend on a per-key signal or a cheap equality check on the raw `builds_v2` string before parsing. Keep only `rec` behind an `Rc` in `QuickPick`. Build a `HashMap<id, &ChampRef>` once in `tiles_of`.

## Comments

- 2026-12-03 — fixed: Builds memo re-parses only when builds_v2 text changes; search borrows the cached recommendation; quick pick uses a HashMap.
