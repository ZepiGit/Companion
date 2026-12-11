# A-coret-02 report

Scope: the 14 owned test files in `crates/companion-core/tests/`. Net diff in owned files:
52 insertions, 82 deletions across 10 files (per `git diff --numstat` scoped to the owned paths).
No other files were edited. No builds, tests, linters or formatters were run (ticket rule 10);
all verification below is by repo-wide search and reading.

## Done

- **#4** `tests/overlay_wards_panel.rs`, `the_support_exclusion_survives_a_sale_and_keeps_counting_deltas`:
  removed the trailing zero-count support-item block (9 lines). Proof of redundancy:
  `exactly_the_eight_support_items_exclude_a_player` in the same file drives `trackable_with(3865)`
  with the same support item at `count: 0, slot: 0` and asserts `!trackable`; support exclusion
  depends on membership, not on the ward stack count that differed (2 vs 1). The sale-stickiness
  and delta assertions of the test are unchanged.
- **#6** `tests/pet.rs`: deleted the local `cell_of` helper (10 lines) and changed its only call
  site to `pet::cell_of(&grid, 34.0, 40.0)`. Identical behavior: production
  `companion_core::pet::cell_of` (src/pet.rs:348) uses `CELL` (= 4.0, matching the local literal)
  and the same `(y - 1.0)` row shift and bounds checks. Repo grep after the edit: no local
  `fn cell_of` remains in the test file; `pet::cell_of` was already used at line 50 of the same file.
- **#12** `tests/prefs.rs`, `desktop_shell_switches_are_off_until_written`: corrected the stale
  comment (both switches are implemented now: `minimizeTray_v1` hides to the tray and
  `autoStart_v1` writes the autostart entry — see companion-app `desktop/window.rs` and
  `desktop/autostart.rs`) and removed the redundant
  `assert!(!store.get_bool(key).unwrap_or(false))`, which could never fail after the preceding
  `assert_eq!(store.get_bool(key), None)` in the same iteration.
- **#14** `tests/profile.rs`, `trends_context_validation_matches_the_js`: removed the final
  assertion `assert!(!ctx.runes_applicable || ctx.mode == "ARAM")`. It is vacuous: `ctx.mode`
  was asserted equal to `"ARAM"` three lines earlier, so the second disjunct is always true and
  the assertion can never fail independently. All other assertions of the test unchanged.
- **#32** `tests/profile_collection.rs`, `the_page_reproduces_the_js_golden_for_every_state_of_its_controls`:
  replaced the inline `catch_unwind` + manual re-panic `check` closure with
  `common::assert_case(&format!("{} ({label})", golden.id), &actual, &expected)`, which produces
  the byte-identical failure message (`case {id} ({label}) diverges: {message}`). Swapped the
  `assert_json_close` import for `assert_case`; grep confirms `assert_json_close` has no remaining
  use in this file and `assert_case` is the only new use.
- **#33** `tests/profile_history.rs`: moved the doc comment "The pinned oracle clock
  (tools/oracle/load-ui.mjs ORACLE_NOW_MS)" from `FULL_RUNES_JSON` (where it incorrectly sat)
  onto `ORACLE_NOW_MS`, directly below it. Header provenance citations of `ui/` and
  `tools/oracle/` were left untouched per Rule 3.
- **#56** `tests/profile_pool.rs`: extracted `pool_env(assets: &Assets, lang: Lang, oracle: &Value) -> PoolEnv`
  and replaced both verbatim constructions (in `rendered` and in
  `the_builds_shortcut_selects_the_champion_with_its_name_or_an_empty_one`) with calls to it.
  Identical fields: `assets`, `lang.code()` (returns `&'static str`), `now_ms` from
  `oracle["nowMs"]`. Added the `Assets` and `Lang` imports the helper signature needs; `PoolEnv`
  remains used as the return type.
- **#57** `tests/profile_pool.rs`, `toggling_a_row_only_changes_its_own_panel_state`: the test
  previously compared only golden rows with each other (open panel vs closed panel, both from
  the fixture) and never compared the Rust panel against the golden. It now also asserts
  `assert_json_close(opened_row, &expected_row(jinx))` and
  `assert_json_close(opened_row, &expected_row(closed))` for the `champ-pool-row-222` row from
  `rendered(&oracle, spec, &[222])`, reusing the existing `expected_row` projection (strips the
  component-only `hidden` key) that the passing `fixture-stats-open-all` view replay already
  applies to the same row. The golden-vs-golden assertion stays (see #58).
- **#59** `tests/rec_model.rs`, `run_render` "lang" step: deleted
  `page.store.insert("uiLang_v1".to_owned(), page.lang.code().to_owned())`. Proof of zero
  readers: repo-wide grep for `uiLang_v1` in this file now returns nothing; `Page.store` is read
  only via `tier()` (`recTier_v1`), `region()` (`recRegion_v1`) and element keys
  (`element_key(elem)` in `with_inputs`, `legacy_element_writes` in `Page::new`). The language
  itself flows through `Page.lang` into `PageInputs.lang`, which is unchanged.
- **#63** `tests/rec_model.rs`, `Page::with_inputs`: replaced the inline
  `if self.compact { &catalog.compact } else { &catalog.assets }` selection with
  `self.assets(catalog)`, the pre-existing helper on the same `impl Page` (lines above
  `with_inputs`) returning exactly that selection. Identical result and lifetime.
- **#65** `tests/rec_model.rs`, `every_golden_case_is_reproduced`: added
  `assert!(cases.len() >= 146, ...)` after loading the golden file (the file currently records
  146 cases including the `catalog` case; verified by parsing the JSON), mirroring the minimum-
  case guards of sibling harnesses (e.g. overlay_wards_panel >= 60, trends_view >= 60). Silent
  loss of golden cases now fails the test instead of staying green.
- **#66** `tests/rec_model.rs`, `project_matchups`: replaced the hardcoded
  `detail.applied.hidden[7]` with an `ELEMENTS.iter().position(|elem| *elem == "matchups")`
  lookup (with an expect naming the invariant). Identical today because
  `ELEMENTS[7] == "matchups"` (src/rec_model/visibility.rs), and no longer silently coupled to
  the ordering. The `dataState` slot indices (0..4) in `data_state(detail, slot)` callers were
  **not** changed: there is no named accessor for them in src — see Cross.
- **#75** `tests/shell.rs` header: corrected the spec citation. The header claimed
  `preview.spec.js` with the title "Terminal is the fixed design and autoscale toggles from
  Settings" pins the 1.07 value; grep shows that case lives in
  `tests/preview/next/settings.spec.js:156` with the title "Terminal is the fixed design and the
  autoscale switch toggles from Settings" (and asserts zoom 1.07 at 1280×720 there), while
  `tests/preview/preview.spec.js` contains no autoscale case. The `ui/` provenance sentences in
  the header were left untouched per Rule 3.
- **#79** `tests/trends_view.rs`: deleted `Replay::apply` and converted all six call sites
  (one in `Replay::restore`, five in `run`) to `apply_all(vec![step])`. Identical behavior for a
  single step: `apply_all` sets the route, pushes the fetch request, and then settles it with
  the same `answer_now` data before returning — the same sequence of `page.settled` calls
  relative to every other page call as the deleted `apply`. Grep after the edit: no
  `fn apply(` and no `.apply(` call sites remain; `apply_all` semantics and its doc comment are
  unchanged.

Files changed (owned paths only; insertions/deletions per `git diff --numstat` scoped to them):
`overlay_wards_panel.rs` 0/9, `pet.rs` 1/11, `prefs.rs` 3/6, `profile.rs` 0/1,
`profile_collection.rs` 2/12, `profile_history.rs` 1/1, `profile_pool.rs` 23/11,
`rec_model.rs` 11/8, `shell.rs` 4/3, `trends_view.rs` 7/20. Total 52 insertions, 82 deletions.
`profile_overview.rs`, `relative_time.rs`, `sequence.rs`, `settings_model.rs` are unchanged.

## Deleted tests

none — no test function was deleted. Two assertions were removed where they were provably
incapable of failing independently of an assertion kept in place (#4: the same input/assertion
exists in `exactly_the_eight_support_items_exclude_a_player`; #14: the disjunction implied by
the preceding `assert_eq!(ctx.mode, "ARAM")`), and one redundant assert was removed under #12
(implied by the preceding `assert_eq!(..., None)` in the same loop iteration). No test was
skipped, ignored or weakened beyond those three lines.

## Cross

True findings that need edits outside the owned paths (exact changes):

- **#15** `crates/companion-core/src/profile.rs:750`: add
  `#[cfg(any(test, feature = "test-support"))]` above `pub fn pool_matches`. Repo grep for
  `pool_matches` across all crates (src and tests) yields only this definition and the
  integration test `pool_matches_filter_queues_and_modes` in tests/profile.rs — no production
  caller. The core crate's dev-dependency already enables `test-support`
  (`companion-core = { path = ".", features = ["test-support"] }` in its Cargo.toml), so the
  integration test keeps compiling. Do not delete the test; gating the function is the fix.
- **#28** Move `every_rarity_class_has_its_gem_rule_and_its_colour_token_in_the_stylesheets`
  (currently tests/profile_collection.rs:607, one of the owned files) out of companion-core into
  companion-app tests: create the test in a companion-app test file (e.g.
  `crates/companion-app/tests/…`) reading `include_str!("../assets/profile.css")` and
  `include_str!("../assets/tokens.css")` relative to the app crate instead of
  `../../../crates/companion-app/assets/…`, then delete the test from
  `crates/companion-core/tests/profile_collection.rs`. Not done here: the destination file is
  outside owned paths and creating it is forbidden by Rule 1.
- **#61** Update `docs/APP_TESTS.md:25`: the line reference
  `crates/companion-core/tests/rec_model.rs:1168::every_golden_case_is_reproduced` is stale;
  after this ticket's edits the function is at `tests/rec_model.rs:1164`. Change `1168` to
  `1164` (or drop the line number). The header provenance paths in rec_model.rs itself were
  left per Rule 3.
- **#76** `crates/companion-core/src/trends/chart.rs`: gate `pub const POINT_HOVER_RADIUS`
  (line 30) and `pub const LINE_WIDTH` (line 32) behind
  `#[cfg(any(test, feature = "test-support"))]`. Repo grep: their only uses outside the
  definition are in tests/trends_view.rs `described()` (the golden Chart.js config comparison,
  lines ~272–274); nothing in src, companion-overlay or companion-app reads them. `POINT_RADIUS`
  (line 26) shows the same pattern (definition + test use only) and should be gated together
  with them. The test keeps importing them; the core dev-dependency enables the feature for
  core's own integration tests. Not changed in the test to literals on purpose: the constants
  are the source of truth the golden comparison pins.
- **#77** One shared trends champs fixture: add
  `pub fn trends_champs() -> BTreeMap<i64, TrendsChamp>` (103 Ahri/"ahri", 266 Aatrox/"aatrox")
  to `crates/companion-core/tests/common/mod.rs` and use it from
  `tests/trends_view.rs` `champs()` (line 25) and `tests/profile.rs` `harness_champs()`
  (note: `harness_champs` currently holds only the 266 entry, so it changes from a subset to
  the full fixture — check its call sites first). The third verbatim copy lives in
  `crates/companion-app/src/champs/trends/chain_tests.rs:19`; companion-app cannot import
  core's `tests/common`, so that copy needs either a `test-support`-gated helper in
  companion-core src or stays as the app-local fixture. Both `tests/common/mod.rs` and the app
  file are outside this ticket's owned paths.
- **#66 (remainder)** The remaining index coupling is `data_state(detail, slot)` in
  tests/rec_model.rs (slots 0–4 into `detail.sticky.data_state[slot]`). There is no named
  per-host accessor in src (`crates/companion-core/src/rec_model/` sticky state is a positional
  array), so removing the coupling needs a src change (named fields or constants for the five
  host slots) owned by another ticket; the test-side indices then adopt those names.

## Bugs

none verified. Two candidate divergences were checked by reading the code and are recorded as
RULE verdicts, not bugs, because the faulty behavior could not be established from the code
alone: **#10** (`prefs::hold_config_for` vs `overlay::panels::hold_config_for` differ in types
and in the "itemdiff is always hold" rule, but which behavior the persisted itemdiff entries
exercise is a product decision, not provable from these test files) and **#64**
(`run_banner`'s first-match name lookup vs production `champ_id`'s last-match loop — they
differ only when two champions normalize to the same name/slug, which the recorded catalogs do
not contain; whether the JS oracle was first- or last-match cannot be established from the
current tree, since `ui/` is gone).

## Checks for the orchestrator

No builds/tests were run by this agent (ticket rule 10). Suggested gates, scoped to the changed
files first:

1. `cargo test -p companion-core --test overlay_wards_panel --test pet --test prefs --test profile --test profile_collection --test profile_history --test profile_pool --test rec_model --test shell --test trends_view`
   (from the repo root; on Windows/Git-Bash use `cargo +stable-x86_64-pc-windows-gnu` per
   CLAUDE.md). The sensitive spots are:
   - `profile_pool::toggling_a_row_only_changes_its_own_panel_state` — new Rust-vs-golden
     comparisons via `expected_row` (shapes proven by the existing `fixture-stats-open-all`
     view replay applying the same projection to the same row, but first execution is here);
   - `profile_pool::pool_env` helper lifetimes (`Assets`/`Lang` imports are new);
   - `trends_view` — six `apply_all(vec![…])` conversions after deleting `Replay::apply`;
   - `rec_model::every_golden_case_is_reproduced` — the new `cases.len() >= 146` guard
     (golden JSON currently holds 146 cases including `catalog`; verified by parsing it);
   - `profile_collection` — `assert_case` import swap (`assert_json_close` verified unused in
     that file by grep after the edit);
   - `pet` — `pet::cell_of` is `pub` in companion-core/src/pet.rs:348.
2. `cargo fmt --all -- --check` scoped check on the ten changed files (one multi-line
   `apply_all(vec![Step { … }])` and the `pool_env` insertion follow existing style but were
   not formatter-verified).
3. `cargo clippy -p companion-core --all-targets -- -D warnings` — watch for unused-import
   warnings in `profile_collection.rs` (import swap) and `profile_pool.rs` (new `Assets`/`Lang`
   imports, both used by the helper signature).