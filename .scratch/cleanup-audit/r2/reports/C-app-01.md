# C-app-01 report

Verdicts: DONE 13, ALREADY 6, BUG 8, CROSS 11, RULE 9, NOCHANGE 4, DUP 106 (157 total).

Files changed (all inside the owned paths):
`crates/companion-app/src/app.rs`, `crates/companion-app/src/backend_web.rs`,
`crates/companion-app/src/builds/escape.rs`, `crates/companion-app/src/builds/image_tests.rs`,
`crates/companion-app/src/builds/mod.rs`, `crates/companion-app/src/builds/probuilds_card.rs`,
`crates/companion-app/src/champs/detail/actions.rs`.
No change was needed in `builds/import_export.rs`, `builds/list.rs`, `builds/search.rs`,
`builds/patch_tests.rs` (their findings are BUG/CROSS/ALREADY/RULE/DUP only).

## Done

- `backend_web.rs` (#11): deleted `impl Default for WebMockBackend` and
  `impl Default for StubBackend`. Repo-wide search for
  `WebMockBackend::default` / `StubBackend::default` / `AppBackend::default`
  found zero callers; construction is via `new()` (state.rs, desktop/backend.rs)
  and the unit struct in the stub test.
- `backend_web.rs` (#15): module doc and the `StubBackend` docstring no longer
  claim the desktop shell is unwired. They now state that the desktop shell has
  its own `DesktopBackend` around the in-process backend and that the stub is
  the headless/no-host fallback. The stub's invoke error text is deliberately
  unchanged (rule 4: error texts stay).
- `backend_web.rs` (#23, #30): renamed two tests whose names overclaimed their
  bodies (bodies unchanged): `stub_backend_ends_the_event_stream_and_fails_commands`
  → `stub_backend_ends_the_event_stream`,
  `the_web_event_stream_knows_every_contract_event` →
  `the_contract_event_list_has_19_entries`. Neither old name is referenced in
  docs or tests (searched).
- `app.rs` + `builds/mod.rs` (#32): narrowed to `pub(crate)` —
  `SHELL_ROOT_CLASS`, `ProRowOpen` (struct and field), `provide_pro_row_open`,
  `item_context_of`, `item_version`, `use_item_db`, both `wall_clock_ms`
  variants. Proof: no uses in `crates/companion-app/tests/` or any other crate
  (searched each name); all callers are inside the app crate. Items the
  integration tests use directly (`SHELL_CSS`, `WRAPPER_CSS`, `BuildsCtx`,
  `Shared`, `use_builds_ctx_with_clock`, `Clock`, `BuildsTab`) stay `pub`, as
  do the already-`pub(crate)` escape items.
- `builds/escape.rs` (#35): migrated the pro-row Escape bridge to the generic
  frame `crate::live::draft::bridges::use_bridge`. Deleted the local
  frame/`NEXT_BRIDGE_ID`/`install_script`/`teardown_script` copies; what
  remains is `SLOT = "__companionProRowEscape"` plus `BRIDGE_BODY` (the same
  document listener, now registering with the frame's `{ signal }`). The
  composed script is step-for-step the old one: previous install released,
  controller/finish/install under the same window slot, same guards, same
  `dioxus.send("escape")`, same teardown by id. `handle_message` now takes
  `&Value` (the generic frame's channel type) and applies the same
  `is_escape_message` check. The module's unit tests were rewritten
  name-preservingly to assert on `BRIDGE_BODY` and on the generic
  `install_script`/`teardown_script` output, covering the same properties
  (message agreement, old-listener guards, shell-root skip order, id-scoped
  teardown, release ending the channel). Public signature
  `use_pro_row_escape_bridge(ProRows)` is unchanged, so `app.rs` needed no edit.
- `builds/image_tests.rs` (#53, my half): `img_tag` is now `pub(crate)` and the
  module is `pub(crate) mod image_tests`, making the builds copy the shared
  canonical one (its path sorts before `champs/detail/pro_detail_tests.rs`).
- `builds/image_tests.rs` (#54, my half) + `builds/mod.rs`: catalog seeding
  extracted to `builds::seed_test_catalogs(state, version)` (cfg(test)); the
  `tab_page` seeding in image_tests.rs now calls it. Identical steps:
  `test_item_rows` → `parse_item_db` → `CatalogState::Ready` items/item_rows/
  meta → Diana selected.
- `builds/image_tests.rs` (#56): added `escape.rs` to the plain-img source
  guard; it was the only builds product file missing. Verified by search that
  no listed file contains `img {` (only the guard itself matches).
- `builds/mod.rs` (#69): removed the consumer-less class `builds-order-card`
  (now `class: "card"`). Proof: repo-wide search (all crates, assets, preview
  tests, tools) found only the rsx occurrence; no CSS rule, selector, SSR pin
  or Playwright spec mentions it.
- `builds/mod.rs` + `builds/probuilds_card.rs` (#114): new
  `probuilds_card::slug_in(champions, champion)`; `slug_of` (tracked `read()`),
  `start_waiting` (`peek()`) and the `quick_request` memo in mod.rs (Assets
  champs map) all call it. The read/peek call sites are preserved, so tracking
  behavior is unchanged; the three lookups were the same map get + slug clone.
- `builds/probuilds_card.rs` + `champs/detail/actions.rs` (#102): shared
  `pro_favorite_name(m)` (`Pro: <name>`, empty → `Match`) and
  `pro_favorite_removing(list, name)` in probuilds_card.rs (`pub(crate)`), used
  by both `save_as_favorite` (builds) and `save_pro_favorite` (champion
  detail). Identical formatting/decision code removed from both. The
  surrounding tails stay separate on purpose: they differ (ctx dispatch vs
  store dispatch, silent vs logging failure branches, `edit_in_builds_tab`
  only on the detail page), so a full merge would change behavior.
- `builds/probuilds_card.rs` (#111): `ProDetail`'s rune-name closure now calls
  core `companion_core::profile_history::rune_name(assets, id)`
  (missing/empty → `""`, exactly the old closure's result for every id).
  Icon fallback chains were already centralized: every site in the owned files
  goes through `builds::icon_fallback` (search shows the only
  `icon_url(...).or_else(item_icon_url)` left is inside that helper itself).
  `spell_name` and `item_title` were *not* changed: no identical core helper
  exists (`item_title` differs on the empty-name edge — the core copies return
  `""` where the app returns `Item <id>`).
- `builds/probuilds_card.rs` (#139): `rebuild_pro_list` is now private (only
  called inside probuilds_card.rs, twice) and `use_pro_loader` is `pub(crate)`
  (only called from builds/mod.rs). `pro_summary`, `ProList`, `ProBuildsCard`,
  `SkillMatrix` stay `pub` because integration tests use them.
- `champs/detail/actions.rs` (#154): `run_auto_import`'s two near-identical
  async blocks now both call the new local `send_import` helper with the same
  command, args (`plan.*.args()`) and log functions (`runes_import_log` /
  `spells_import_log` have identical signatures); the `futures_util::join!`
  and the feedback toast are unchanged. Args conversion is pure, so computing
  it at the call site instead of inside the future changes nothing observable.

## Deleted tests

None. No test body was deleted or weakened. Two tests were renamed only
(see Done, #23/#30); the escape-bridge tests were rewritten to assert the same
properties against the generic frame's composed script.

## Cross

Precise changes for the owners of the other files:

- #10 (replay default method): add a default `replay_after_loading_listener`
  to the `Backend` trait in `crates/companion-ipc/src/backend.rs` implementing
  invoke `ReplayRuntimeSnapshot` + `log_info` on error, then delete the copies
  in `crates/companion-app/src/desktop/backend.rs` (DesktopBackend) and the
  stub in `backend_web.rs`. Caveat the owner must decide centrally: the wasm
  `WebMockBackend` copy first waits for the `loading-screen` listener via an
  eval wrapper, and the stub copy swallows the error silently — a plain trait
  default changes both behaviors.
- #33 (`in_runtime` copies): `builds::in_runtime` (builds/mod.rs, `pub(crate)`,
  cfg(test)) is the canonical copy. Replace the private copies in
  `crates/companion-app/src/state.rs` (test module) and
  `crates/companion-app/src/live/draft/chain_tests.rs` with
  `use crate::builds::in_runtime;`. `crates/companion-app/tests/overlay_chains.rs`
  is an integration test and cannot see `pub(crate)` items; it needs either a
  `pub` helper or a test-support export from the app crate.
- #46: in `crates/companion-app/src/champs/escape.rs`, migrate the drawer
  Escape bridge to `live::draft::bridges::use_bridge` (slot
  `__companionEscape`), replacing its frame/`NEXT_BRIDGE_ID`/scripts, and
  adjust its script-string tests alike. Note its current slot stores
  `{ id, controller }` and ends with `await new Promise(() => {})`, which the
  generic frame replaces with `install.release()` + `await finished`.
- #49: in `crates/companion-app/tests/builds_ssr.rs` (lines ~35, ~47) and
  `crates/companion-app/tests/common/preview_support.rs` (lines ~29, ~44),
  replace the local `meta()`/`item_rows()` fixture builders with one shared
  helper in `tests/common/` (or reuse the builds test fixtures if exposed).
- #53: in `crates/companion-app/src/champs/detail/pro_detail_tests.rs` (line
  18), delete the local `img_tag` and add
  `use crate::builds::image_tests::img_tag;`.
- #54: in `crates/companion-app/src/builds/lane_tests.rs` (`probe`), replace
  the catalog-seeding block with `super::seed_test_catalogs(&state, VERSION)`
  (now available from builds/mod.rs; lane_tests is not in this ticket's owned
  paths, so it was left untouched).
- #58: in `crates/companion-core/src/builds_model/import.rs`, decide centrally
  about `export_text`/`export_item_set` (and their `pub use` in
  builds_model.rs:31): their only callers are the unit tests in the same file.
  Deleting them is a core change; the sentence in the app's
  `builds/import_export.rs` doc is accurate as written.
- #81: in `crates/companion-app/src/champs/picker.rs` (magnifier svg at ~line
  40), replace the inline svg with a shared `pub(crate)` component. The
  canonical copy is the builds one (path sorts first); per rule 3 this ticket
  did not widen visibility on its own.
- #104: extract the pro-list toggle button (builds/probuilds_card.rs
  `builds-probuilds-toggle` and champs/detail/probuilds.rs
  `rec-probuilds-toggle`) into one component in probuilds_card.rs taking
  `button_id`, `list_id`, `expanded`, `hidden`, `lang` and an `on_toggle`
  callback; adopt it in champs/detail/probuilds.rs. `scroll_list_top` is
  already shared.
- #134: in `crates/companion-core/src/rec_model/chain.rs`, ungate
  `ProToggle::row_hidden` (currently
  `#[cfg(any(test, feature = "test-support"))]`, line ~73) or expose the rule
  in production code; then `builds/probuilds_card.rs` `ProList` can call
  `ProToggle { rows, expanded }.row_hidden(index)` instead of its inline
  `index >= INITIAL_ROWS && !expanded`, and the builds toggle's
  `row_count <= INITIAL_ROWS` can use `ProToggle::hidden()` (already ungated).
- #145: add a shared recommendation-args builder in companion-core (the shape
  built inline at `rec_model/chain.rs` ~line 400) and call it from
  `builds/search.rs` `load_quick_pick` instead of its hand-built `json!`.

## Bugs

Verified faulty behavior (not implemented here per rule 4):

- #7/#62/#147/#59/#138 (hardcoded UI text): trigger — any non-German (or, for
  the German titles, any English) locale. Effect — visible wrong-language
  text: English skip links + German storage-error sentence in app.rs; German
  "Nach oben"/"Nach unten"/"Aus dem Build entfernen" titles and a drag-handle
  tooltip showing the *build-mode* label (`builds.modeBuild` key reused) in
  list.rs; English import placeholder "One item per line" (pinned by
  `builds_ssr.rs:428`); English "Clear" title, German "(Komponente)" and
  "Keine Treffer." in search.rs; German pro-favorite button title in
  probuilds_card.rs. Fix needs new i18n keys in
  `crates/companion-core/assets/i18n.json` (outside owned paths) plus the SSR
  pin update — a visible-text change, hence not done here.
- #8 (digit shortcuts on desktop): trigger — press 1–5 in the desktop exe.
  Effect — nothing happens: `install_document_shortcuts` is a no-op off wasm
  (router.rs) and no other desktop input path handles digits; the web build
  works. Fix belongs to the router/desktop input layer (outside owned).
- #146 (Enter in item search): trigger — type a query whose top hit is already
  a quick-pick tile, press Enter. Effect — the item is added even though the
  results grid deliberately hides it as already shown (the Enter path searches
  with limit 1 and no quick-pick exclusion).
- #156 (silent favorite failure): trigger — click "★ Favorit" on the champion
  page while the stored builds JSON cannot be parsed as `BuildData`. Effect —
  `save_pro_favorite` returns with no toast and no log, unlike its
  champion/db/empty-branches which log. Fix: log in that branch (a behavior
  change, lookup in actions.rs `save_pro_favorite`).

## Checks for the orchestrator

No builds/tests were run by this agent. Suggested gates:

1. Format/lint/test both workspaces, e.g. `scripts/gates.sh rust` (fmt check,
   clippy `-D warnings`, tests for root + app workspaces).
2. Targeted tests most exposed to these edits:
   `cargo test` in `crates/companion-app` for `builds::escape` (rewritten
   bridge tests), `backend_web` (renamed stub/count tests), `image_tests`
   (plain-img guard now includes escape.rs; tab seeding via
   `seed_test_catalogs`), `builds_ssr` (pro favorite, quick pick, placeholder
   pin at line 428 unchanged), and the champs detail `outcome` test.
3. The visibility narrowings (#32/#139) are the main compile-risk: confirm no
   `unused`/`private_bounds` warnings, in particular
   `ProRowOpen`/`provide_pro_row_open` (app.rs), `wall_clock_ms`
   (data/static_data.rs, champs/detail), `use_item_db` (live/board) and
   `slug_in` (builds/mod.rs quick_request).
4. `npm test` (node contracts) and, if the class removal (#69) or toggle
   markup questions arise, the preview suite selection covering the builds
   tab — the class removal was verified by repo-wide grep only.
5. Desktop/wasm compile: the escape migration touches the shared
   `use_bridge` path used by both renderers; `scripts/gates.sh win` plus the
   wasm build in `npm run verify` cover both cfgs (the `wall_clock_ms` pair
   is cfg-split).
