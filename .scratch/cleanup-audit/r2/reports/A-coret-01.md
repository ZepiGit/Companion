# A-coret-01 report

All 111 findings verified against the current tree (repo-wide `rg` over all six
crates' `src`/`tests`, `tests/preview`, `tools`, `scripts`). Line numbers at
audit time were stale; every item was located by symbol. No builds/tests were
run (ticket rule 10).

Verdict counts: DONE 26 · ALREADY 9 · FALSE 3 · RULE 36 · CROSS 6 · NOCHANGE 1 ·
DUP 30 · BUG 0. Total 111.

## Done

- `crates/companion-core/tests/assets_url.rs` — the `champs` table closure in
  `assets_of` duplicated the `ChampionAsset` construction of `champ_row` in the
  same file; closure replaced by `champ_row`. Identical fields/defaults
  (slug/name/title `""`, abilities parse-or-default). (#3)
- `crates/companion-core/tests/catalog_loads.rs` — added `waiting_items` /
  `waiting_meta` unpacking helpers; 13 `ItemStep::Waiting`/`MetaStep::Waiting`
  destructure blocks replaced. The `Some(call)`/`None` call assertions are
  preserved at every site, so pass/fail is unchanged. The identical
  items-EN + meta-EN setup blocks in `a_failed_manifest_...` and
  `a_cold_load_...` now both go through the helpers. (#9, #10)
- `crates/companion-core/tests/common/mod.rs` — new shared helpers:
  `lang_of_code`, `manifest_news(version, recheck_after_ms)`,
  `assert_cases_present`, `champion_meta_of`, `preview_item_db`.
- `crates/companion-core/tests/item_status.rs`, `catalog_loads.rs`,
  `champs_model.rs` — `news`/`news_after`/`news_of` bodies now delegate to
  `common::manifest_news` (recheck 0 for champs_model, `VERSION_TTL_MS`
  elsewhere; struct fields identical). (#49)
- `crates/companion-core/tests/overlay_cards.rs` — local `lang_of(code)`
  deleted; `common::lang_of_code as lang_of` imported (same `expect`).
  (#12, lang part)
- `crates/companion-core/tests/overlay_next_buy.rs` — `catalog_of` body
  replaced by `common::preview_item_db` + `common::champion_meta_of`
  (byte-identical construction). (#105)
- `crates/companion-core/tests/overlay_item_diff_view.rs` — `catalog_of` and
  local `champion_meta_of` replaced by the common helpers; `noItems` guard
  kept locally. (#105)
- `crates/companion-core/tests/overlay_skills.rs`,
  `overlay_item_diff_view.rs`, `overlay_next_buy.rs`, `overlay_timeline.rs` —
  required-cases guard bodies replaced by `common::assert_cases_present`
  (same panic text `golden file is missing {id}`). (#98, #108)
- `crates/companion-core/tests/overlay_cards.rs` — `seed_control` helper
  replaces the duplicated control-seed `match` in the controls replay and the
  preflight replay (enabled snapshot first, then the case snapshot; `null`
  seeds nothing). (#84)
- `crates/companion-core/tests/overlay_cards.rs` — inline default snapshot in
  the tracker-settings replay replaced by the existing `default_snapshot()`
  (token-identical JSON). (#86)
- `crates/companion-core/tests/overlay_cards.rs` — `bool_or_null` wrapper
  inlined at its two callers (`spec["initial"].as_bool()`,
  `op["value"].as_bool()`) and deleted; local `ORACLE_NOW` const replaced by
  the file-level `ORACLE_NOW_MS` (same value). (#87)
- `crates/companion-core/tests/overlay_cards.rs` — 14 golden count guards
  `>= N` replaced by exact counts counted from `overlay_cards.json`:
  record 14, controls 24, relic 17, loadscreen 17, calibration 14,
  monitor/bind- 13, hold 8, hotkeys 6, jungle/proposal- 15, jungle/merge- 15,
  jungle/controller- 16, jungle/settings- 27, preflight 15, preview 27.
  Strengthening only; every count verified against the frozen golden. (#88)
- `crates/companion-core/tests/overlay_cards.rs` — literal registry asserts
  (11/12/8/11) removed from `the_registry_counts_are_pinned`; the golden
  `counts` compare in the same test pins the same numbers (golden
  `registry/definitions` counts verified: 11/12/8/11). (#93)
- `crates/companion-core/tests/draft_board.rs` — golden count guard `>= 45`
  replaced by exact `== 54` (54 cases counted in `draft_board.json`). (#40)
- `crates/companion-core/tests/minimap.rs` — golden loop replaced by
  `common::check` (function-name assert kept inside the closure); six
  one-line live-variant helpers replaced by `live11_with`/`live12_with`
  closure factories, all 11 call sites updated with identical mutations.
  (#66, #65)
- `crates/companion-core/tests/loadscreen.rs` — golden loop replaced by
  `common::check`. (#58)
- `crates/companion-core/tests/overlay_b.rs` — four handmade golden loops
  replaced by `common::check`; `Date.__*Oracle` function asserts kept in the
  closures. (#76)
- `crates/companion-core/tests/overlay_callouts.rs` — hand-rolled golden
  loader (`golden()` reading the JSON file) deleted; `mod common` added and
  `pure_cases` rewritten over `common::load_golden`
  (`case.args[0]=="pure"`, `args[3..]`, id/result passthrough). (#78)
- `crates/companion-core/tests/champs_model_rules.rs` — file header rewritten:
  it claimed golden-unrecordable rules plus eight `ui/tests` ports; the file
  actually tests locale ordering, rank tables, selection scope, tier window
  and load state machine, Mayhem hub/pool, deep dive and augment envelopes.
  (#16)
- `crates/companion-core/tests/context.rs` — ticket 10/11 references and the
  commit hash `(1474460)` removed from comments. (#30)
- `crates/companion-core/tests/items.rs` — ticket 12 / ticket 11 references
  removed. (#52)
- `crates/companion-core/tests/minimap.rs` — ticket 15 reference removed. (#64)
- `crates/companion-core/tests/overlay_a.rs` — ticket 18 reference removed;
  heal doc corrected: the `ceil` happens in the relic model (caller) and in
  `timers::clock_text`, not inside `relics::label_for`; the gold boundary
  is `color_for < 30`, so a 29.1 remainder (labelled "30" after the model's
  ceil) already reads gold. (#70)
- `crates/companion-core/tests/overlay_cards.rs` — `(Build 34/35)` reference
  and `ticket 78, gap 46` references removed (#89, ticket/build-number part).
  The `// ----` banner lines and mid-file `use` blocks named in #89 were left:
  they are cosmetic placement, moving them is a reformatting change with no
  behavioral content (see NOCHANGE note in TSV #38 for the analogous call).

## Deleted tests

Rule 6c (asserts only on its own golden fixture, calls no product code):

- `every_ported_js_test_has_a_golden_case` (`draft.rs`) — proof: body only
  calls `load_golden("draft")` (test-common) and asserts case-id prefixes
  exist in the golden file; no `companion_core` product call. (#35)
- `golden_case_ids_are_unique` (`draft.rs`) — proof: body only calls
  `load_golden("draft")` and asserts the loaded ids are unique in a
  `BTreeMap`; no product call. The now-unused `BTreeMap` import was removed.
  (#35)

No other tests were deleted, skipped or weakened. The registry literal
asserts in #93 were removed lines inside a kept test (golden compare in the
same test pins the same numbers). The exact-count guards (#40, #88) only
strengthen.

## Cross

Precise changes for the owning/central engineer:

- #27 `crates/companion-ipc/tests/common/mod.rs:59` — `assert_json_close` is
  token-identical to `crates/companion-core/tests/common/mod.rs`. Share it:
  either move the helper into a small shared test-support crate used by both
  test suites' `common` modules, or include core's file by `#[path]`. The ipc
  copy cannot call core's `tests/common` today (separate test crates).
- #29 `crates/companion-core/tests/profile_pool.rs:202-211` — the
  `catch_unwind` + panic-message extraction duplicates
  `common::assert_case` (`crates/companion-core/tests/common/mod.rs:90-96`);
  profile_pool already has `mod common`, so replace its extraction block with
  `common::assert_case(&golden.id, &actual, &expected)`-equivalent usage in
  `check_view`. File not owned here.
- #39 `crates/companion-app/tests/live_draft_ssr.rs` — `golden()` /
  `lines_of` / `compare` helpers duplicate the core `draft_board` check
  helpers in another crate. Extract a shared DOM-line compare helper into
  `crates/companion-app/tests/common/` (or a test-support crate) and use it
  from both. App file not owned.
- #40 companion copy: `crates/companion-app/tests/live_draft_ssr.rs:84`
  `assert!(cases.len() >= 45)` should become `== 54` to match the core guard
  now exact. App file not owned.
- #44/#90 golden orphan: `monitor/failed-push-retries` in
  `crates/companion-core/tests/golden/overlay_cards.json` (line 15924) is
  read by no replay (the monitor replay uses prefix `monitor/bind-`, 13
  cases, plus `monitor/signature`). Golden files are never-touch for this
  ticket (rule 5). Central decision: either add a replay for the case in
  `overlay_cards.rs` (failed push retries with the same keys) or remove the
  case from the golden with a deliberate regeneration.
- #46 `crates/companion-core/src/item_status.rs:439` —
  `ItemLoads::is_running` is used only by `tests/item_status.rs` (:396,:434,:453).
  Gate it: `#[cfg(any(test, feature = "test-support"))]` on the method
  (precedent: `storage_switch`, dispatchers). Src not owned.
- #51 `crates/companion-core/src/items/availability.rs:59` — `Reason::ALL`
  used only by `tests/items.rs:256,263`. Gate the const behind
  `#[cfg(any(test, feature = "test-support"))]`. Src not owned.
- #12 `crates/companion-core/tests/relative_time.rs:19` — local
  `lang_of(code)` duplicates the new `common::lang_of_code` (panic text
  differs slightly: "a UI language code, got {code}" vs "a known language").
  Replace with the common helper for one panic wording. File not owned.
- #105/#96/#97 `crates/companion-core/tests/overlay_wards_panel.rs` — third
  copy of the preview-catalog construction (`catalog_of`, ~L71-109). Adopt
  `common::preview_item_db`/`champion_meta_of` there, but note its local
  `apply_edits` supports a `copy` edit the common one does not; either keep
  the local `apply_edits` and pass pre-edited items, or first extend
  `common::apply_edits` with the `copy` variant. File not owned.
- #98 wards copy of the required-cases guard
  (`overlay_wards_panel.rs:365`) can adopt `common::assert_cases_present`
  the same way. File not owned.

Already-fixed items verified during this round (verdict ALREADY, no action):
#1 `ability_icon_url` gated at `src/assets_url.rs:291`; #5 `BuildStore` gated
at `src/build.rs:224`; #47 `has_table` absent repo-wide; #57 `live_board`
script gated at `src/live_board.rs:19`; #63 `project_world` gated at
`src/minimap.rs:400`; #74 `CLDR_COMMIT` gated at `src/overlay/app_locale.rs:35`;
#75 all four dispatchers gated; #82 `storage_switch` gated at
`src/overlay_cards/registry.rs:277`; #100 `Side::as_str` gated at
`src/overlay/jungle_route.rs:677`.

## Bugs

None verified. No finding in this ticket described faulty runtime behavior
that reproduced by reading the code; the one behavioral-sounding claim (#56,
round-trip self-comparison) is false — the test compares `db.items()` with a
freshly round-tripped copy, which can genuinely fail if serialization drops
fields.

## Checks for the orchestrator

- `cargo test` for the touched test binaries in `crates/companion-core`
  (workspace root): `assets_url`, `catalog_loads`, `champs_model`,
  `champs_model_rules`, `context`, `draft`, `draft_board`, `item_status`,
  `items`, `loadscreen`, `minimap`, `overlay_a`, `overlay_b`,
  `overlay_callouts`, `overlay_cards`, `overlay_item_diff_view`,
  `overlay_next_buy`, `overlay_skills`, `overlay_timeline`. These are the
  only files changed (plus the two output files under `.scratch/`).
- Watch specifically: `overlay_cards` exact-count guards (counts were taken
  from the frozen golden, but the parent should confirm the golden on disk
  is the one counted); `draft_board` `== 54`; `catalog_loads`
  `waiting_items`/`waiting_meta` tuple let-else patterns; `common`
  `preview_item_db` use from `overlay_next_buy`/`overlay_item_diff_view`
  (import lists changed there); `overlay_b` `Value` import restored.
- `cargo fmt --check` / clippy over the core workspace per repo gates
  (`scripts/gates.sh rust`); no build was run here per ticket rule 10.
- Net line delta in owned files (git numstat, this agent's files):
  +245 / −439 across the 20 touched test files (includes the two deleted
  draft meta tests, 40 lines).
