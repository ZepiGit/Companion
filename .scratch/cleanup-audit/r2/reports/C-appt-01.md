# C-appt-01 report

Owned files audited: `crates/companion-app/tests/builds_ssr.rs`, `champs_detail_ssr.rs`,
`champs_events.rs`, `champs_ssr.rs`, `champs_trends_ssr.rs`, `common/dom_lines.rs`,
`desktop_shell.rs`, `live_board_ssr.rs`, `live_draft_ssr.rs`, `live_match_context.rs`,
`overlay_card_disclosure.rs`. 125 findings verified; verdicts in
`.scratch/cleanup-audit/r2/verdicts/C-appt-01.tsv`
(DONE 27, ALREADY 7, FALSE 4, RULE 16, CROSS 7, BUG 4, NOCHANGE 6, DUP 54).

## Done

- `crates/companion-app/tests/builds_ssr.rs` — deleted the unused Ahri (103) entry from
  `meta()` (#1). Proof: the only champion ever selected is Diana (131, `loaded()`);
  Jinx (222) appears only as pro opponent; `103`/`Ahri` occurred nowhere else in the file.
- `crates/companion-app/tests/common/dom_lines.rs` — added `pub fn count`, `pub fn attr_of`,
  `pub fn html_escaped` (word-identical copies previously in `champs_ssr.rs` and
  `champs_detail_ssr.rs`, #35) and `pub fn golden_cases(text)` (#74). Both champ files now
  include this module via `#[path]` and import the three helpers; their local copies are
  deleted. `golden_cases` is called by `champs_trends_ssr.rs`, `live_board_ssr.rs` and
  `live_draft_ssr.rs`, whose local golden loaders are deleted. Behavior identical: same
  function bodies, same JSON parse and `cases` clone.
- `crates/companion-app/tests/builds_ssr.rs` — renders now go through the existing shared
  `common/ssr_render.rs::render` (#4, #79): `render_tab` rewritten over it, the two ProList
  mounts (`render_list_in`, `render_list_over`) merged into one `render_list_with` behind
  the unchanged `render_list`/`render_list_in`/`render_list_over` wrappers (#8), and the
  `SkillMatrix` test mount uses `render()` too. `ssr_render::render` performs exactly the
  previous `VirtualDom::new_with_props` + `rebuild_in_place` + `dioxus_ssr::render`
  sequence; the memoized-card test keeps its own `VirtualDom` because it drives the dom
  after rendering.
- `crates/companion-app/tests/builds_ssr.rs` — added `opening_tag()` and replaced the 13
  inline `x[..x.find('>').expect("a tag")]` slices (#10). Added `active_diana_document()`
  as the single `"active":0}}` → `"active":1}}` rewrite, used by both tests that built it
  inline (#12, #15). The age closure in `the_age_of_a_match_follows_the_language_of_the_ui`
  now calls the existing `first_age` (#19). Removed the identity
  `.replace(r"\u{2014}", r"\u{2014}")` on a raw string (#23). `the_total_counts_only_active_legal_rows`
  binds `element_of(&html, "build-gold-total")` once instead of twice (#21).
- `crates/companion-app/tests/champs_ssr.rs` — added `const VERSION` + `icon_url(name)`;
  `row()` and `tile()` share the builder, `seed_meta` and the `ManifestNews` use the
  constant (#53, #61). Added `load_tier_fixture(state, query)` (seed_meta + fixture parse +
  request + apply) used by the three seeded tier tests (#52), and `tier_container(html)`
  replacing the two identical container slices (#59; `between()` lives in the other test
  crate `champs_detail_ssr.rs`, so it is not reachable here).
- `crates/companion-app/tests/champs_detail_ssr.rs` — removed the "Ticket 63" mention from
  the `OLD_IDS` doc comment (#29) and the tautological `assert!(ids.len() >= 30)` on the
  39-element constant array (#42).
- `crates/companion-app/tests/champs_trends_ssr.rs` — `render()` delegates to
  `common/ssr_render.rs::render` (#70); added `replayable(spec)` and used it at both skip
  predicates (held/hash/answer/retry/hashchange) (#76).
- `crates/companion-app/tests/live_board_ssr.rs` — the six `compare(...)` blocks per step
  are now one table over `(what, source html, ids, recorded lines)` calling `compare`
  identically per entry (#95).
- `crates/companion-app/tests/live_draft_ssr.rs` — local `golden()` deleted in favor of
  `dom_lines::golden_cases(GOLDEN)` (#94); the now-unused `use serde_json::Value;` removed.
- `crates/companion-app/tests/desktop_shell.rs` — factored the duplicated CSP extraction
  of both CSP tests into `shipped_csp(html)` (#85); removed the two `<=` assertions in
  `the_window_fits_a_1080p_desktop` that the preceding `assert_eq!((width, height),
  (1080.0, 720.0))` already implies (#86; the fit rationale stays as comment).
- `crates/companion-app/tests/overlay_card_disclosure.rs` — removed the "Ticket 78,
  gap 25" prefix from the module doc (#112) and the tautological `assert!(hidden[3])` on
  the test's own `hidden_flags()` fixture (#125).

## Deleted tests

None. No test function was deleted. Three tautological assertion lines were removed
(#42 `ids.len() >= 30` on a constant array, #86 two inequalities implied by the preceding
`assert_eq!`, #125 `assert!(hidden[3])` on the fixture just constructed); each removed
line asserted only what the same test had just fixed by construction.

## Cross

- #3 (fixture duplication): make `item_rows()` and `VERSION` in
  `crates/companion-app/tests/common/preview_support.rs` `pub`, include that module in
  `builds_ssr.rs` and delete its local `fixture()`/`item_rows()`/`VERSION`. `meta()` must
  stay local in `builds_ssr.rs` (it also carries Jinx 222) or `preview_support::meta` must
  gain a parameter. `preview_support.rs` is not owned here (its `item_rows` is currently
  private, so unreachable).
- #11 (i18n key loop): add `pub fn assert_key_in_every_language(key: &str)` to
  `crates/companion-app/tests/common/ssr_render.rs` (asserts `t(key, lang) != key` and
  non-empty for En/De/Es/Ko) and call it from the key lists in `builds_ssr.rs`,
  `champs_ssr.rs` (tab list) and `champs_detail_ssr.rs` (mayhem list), deleting the three
  identical loops. `ssr_render.rs` is not owned.
- #39 (hub render helper): add `pub fn hub_body(view: HubView, lang: Lang, drawer:
  DrawerState) -> String` to `common/ssr_render.rs` and use it from `champs_ssr.rs`
  (`hub_body`, fixed En) and `champs_detail_ssr.rs` (`hub`, lang parameter).
- #47 (listener search): move `listeners_of` from `overlay_card_disclosure.rs` into
  `common/event_fakes.rs` (not owned) and call it from `champs_events.rs` instead of the
  inline `NewEventListener` filter.
- #60 (catalog loader): `crates/companion-app/tests/overlay_ssr.rs` `catalog()` should use
  a shared loader (e.g. `dom_lines::golden_cases`-style `pub fn i18n_catalog()` in
  `common/dom_lines.rs`) and delete its copy; the `champs_ssr.rs` `translation_catalog()`
  copy is canonical (path sorts first) and stays.
- #68 (`champs()` fixture, Ahri 103/Aatrox 266): copies in `champs_trends_ssr.rs:38`,
  `companion-app/src/champs/trends/chain_tests.rs:19` and
  `companion-core/tests/trends_view.rs:29`, none outside this file owned. Consolidate as
  one `pub fn` behind `#[cfg(any(test, feature = "test-support"))]` in companion-core
  (e.g. `crates/companion-core/src/trends/mod.rs`) and call it from all three sites.
- #84 (`lock_env`/`temp_root`/`ENV_LOCK`): identical helpers in
  `crates/companion-backend/tests/paths.rs:14` (different crate). Share via a
  companion-core test-support helper or a backend `tests/common/` module included by both
  test crates (`#[path]`), as `common/dom_lines.rs` is included by app tests.
- Remaining generic `render` copies live in non-owned files (`overlay_ssr.rs`,
  `overlay_chains.rs`, `ssr.rs`, `settings_ssr.rs` partly) — #79 note; migrate them to
  `common/ssr_render.rs` centrally. `overlay_ssr.rs` `golden(id)` and
  `overlay_chains.rs` `golden_cases(prefix)` loaders also stay outside (#94 note).

## Bugs

Verified faulty test behavior (no code changed; strengthening/deleting is outside the
allowed change classes):

- #24 `builds_ssr.rs::every_text_key_of_the_tab_exists_in_the_four_languages` and #65
  `champs_ssr.rs::every_text_key_of_the_champs_tab_exists_in_the_four_languages` check
  `t(key, lang)` from `companion_core::i18n`, whose `Dictionary::t` falls back
  lang → en → key (`crates/companion-core/src/i18n.rs`). Trigger: delete the `de` (or
  `es`/`ko`) text of any listed key — `t()` returns the English text, which is neither
  the key nor empty, so both tests still pass. The strict raw-catalog check exists only
  in `champs_ssr.rs::every_new_ui_text_of_the_central_list_exists_in_the_four_languages`.
  Fix (outside this ticket's classes): read `assets/i18n.json` raw in both tests, as the
  central-list test does.
- #87 `desktop_shell.rs::the_desktop_index_carries_the_shipped_csp` comments "Exactly the
  five hosts of the image-cache allowlist, nothing wider" but asserts each host with
  `csp.contains(host)`. Trigger: add any extra host to `img-src` — all assertions still
  pass while the policy is wider than claimed.
- #99 `live_board_ssr.rs::the_live_board_renders_the_dom_of_the_old_page_after_every_step`
  zips `steps.iter().zip(recorded)` per case with no length check. Trigger: remove the
  last recorded step of one golden case — the zip silently compares only the prefix and
  the test passes (`steps_checked > 150` totals all cases, so it does not catch a
  single-case truncation).

## Checks for the orchestrator

- `cargo fmt --check` and clippy/test for the app workspace
  (`cd crates/companion-app && cargo fmt --all && cargo clippy --all-targets --all-features
  -- -D warnings && cargo test`), especially the touched suites: `builds_ssr`,
  `champs_ssr`, `champs_detail_ssr`, `champs_trends_ssr`, `live_board_ssr`, `live_draft_ssr`,
  `desktop_shell`, `overlay_card_disclosure`.
- Watch for: unused-import warnings in `builds_ssr.rs` (`ssr_render::render` now used by
  `render_tab`/`render_list_with`/SkillMatrix test; `VirtualDom`/`dioxus_ssr` only remain
  in the memoized-card test), `live_draft_ssr.rs` (removed `serde_json::Value` import),
  `champs_trends_ssr.rs` (render delegation; `dom_lines` module inclusion).
- `npm test` / preview gates are unaffected (test-only Rust changes), but run the usual
  gate chain before committing per CLAUDE.md.
