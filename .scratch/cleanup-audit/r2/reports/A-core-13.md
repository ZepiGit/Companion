# A-core-13 report

## Done

- `crates/companion-core/src/rec_model/runes.rs`, `SHARD_ROWS` (#12): deleted the
  literal constant (identical `[5008, 5005, 5007]…` table in
  `profile_history/mod.rs:96` is now the only definition) and replaced it with
  `pub use crate::profile_history::SHARD_ROWS;`. Proof: repo-wide search for
  `5008, 5005, 5007` now hits exactly one definition; `rec_model.rs:59` still
  re-exports the name from `runes`, unchanged.
- `crates/companion-core/src/rec_model/runes.rs`, `build_rune_page` (#18):
  extracted `compact_row(assets, ids)` for the two compact rune rows (primary
  row after the keystone via `runes.get(1..)`, secondary row whole), and removed
  the redundant `assets.rune_trees.is_none()` guard (primary) and
  `is_some()` guard (secondary) — `find_tree` already answers `None` when the
  catalog has no trees. The empty-runes guard stays: without it
  `find_tree(None)` could match a tree whose id key is missing. Identical
  behavior for every input.
- `crates/companion-core/src/rec_model/skills.rs`, `LEVELS` (#26): the magic
  18 (level row `1..=18`, `vec![false; 18]`, `(0..18)`) is now the named
  `const LEVELS: i64 = 18` in this file.
- `crates/companion-core/src/rec_model/visibility.rs`, `mode_hides_runes` /
  `visibility` (#32): `mode_hides_runes` now delegates to `is_alt_game_mode`
  (both names stay public — `rec_model/import.rs` and app `topbar.rs` call
  them), and `visibility()` computes the alt test once as `no_runes` instead of
  calling both functions. Proof of identical behavior: both bodies were
  `mode != Mode::Rift || alt_position(pos)` word for word.
- `crates/companion-core/src/rec_model/visibility.rs`, `Visibility::default`
  (#45): `hidden[7] = true` replaced by the `ELEMENTS` position of `"matchups"`
  (still index 7 today, found by name). The literal at
  `rec_model/chain.rs:659` is outside this ticket's paths (see Cross).
- `crates/companion-core/src/settings_model.rs`, `ConfigStatus::render` (#65):
  the hand-rolled `{name}` replacement loop now resolves the values and calls
  `crate::champs_model::replace_tokens`, which performs the same sequential
  replace-all in the same order (resolution does not depend on the template
  text, so resolving first is unobservable).
- `crates/companion-core/src/trends.rs`, `VALID_TIERS` (#82): const deleted;
  tier membership now tests `champs_model::RANK_OPTIONS` values. Proof of the
  same set: `VALID_TIERS` was
  `all, gold, platinum, emerald, diamond, master, grandmaster, challenger` and
  `RANK_OPTIONS` carries exactly those eight `value`s; the test is membership
  only, so order is irrelevant.
- `crates/companion-core/src/trends.rs`, `VALID_ROLES` (#96): const deleted;
  `lane_context` and the context `role` field now use
  `context::canonical_role(&position)`. Proof: `position` is already
  `normalize_role` output, normalization is idempotent (aliases BOT→ADC,
  UTILITY→SUPPORT, MIDDLE→MID are stable, everything else passes through
  trimmed/upper-cased), so `canonical_role` membership on the normalized value
  is exactly the old `VALID_ROLES.contains` test, and its `Some` string equals
  the normalized position.
- `crates/companion-core/src/trends/chart.rs`, `y_bounds` deleted (#101): its
  only caller repo-wide was `trends/view.rs`; `view.rs` now calls
  `trends::axis_bounds` (the function `y_bounds` forwarded to) directly.
- `crates/companion-core/src/trends/chart.rs`, `LINE_WIDTH` (#102): now
  `#[cfg(any(test, feature="test-support"))]` like `POINT_HOVER_RADIUS` beside
  it. Only reader repo-wide is the golden mirror in
  `crates/companion-core/tests/trends_view.rs`, which already relies on the
  gated `POINT_HOVER_RADIUS` from the same import list.
- `crates/companion-core/src/trends/chart.rs`, `YTick.value` (#106): field
  deleted. Proof of zero reads: repo-wide search for `YTick` hits only
  `chart.rs` (definition + the one construction site, updated); the app chart
  (`companion-app/src/champs/trends/chart.rs`) reads `tick.y` and `tick.label`
  only. The value still feeds `y_of(value)` at construction.
- `crates/companion-core/src/trends/chart.rs` + `trends/layout.rs`,
  `category_fraction` (#114): the category-position formula
  (`index / max(count-1, 1)`) existed in `chart::x_position` and in layout
  `fit_x`'s `pixel` closure; both now call the new
  `layout::category_fraction`. Same operands, same order of operations
  (division, then multiplication by the span/width), so results are bit-identical.
- `crates/companion-core/src/trends/layout.rs` + `chart.rs`, visibility (#118):
  narrowed to `pub(crate)` — `text_width`, `line_height`, `TICK_FONT_SIZE`,
  `TITLE_FONT_SIZE`, `TITLE_PADDING`, `y_position`, `x_position`. Proof:
  repo-wide search finds no use outside `companion-core` (the app chart imports
  only `coord`, `TICK_LENGTH`, `TICK_PADDING`, geometry types); inside the
  crate the users are the sibling modules and the files' own unit tests.
- `crates/companion-core/src/trends/route.rs`, `ROLES` (#132): const deleted;
  deep-link role alternatives are the lower-cased `VALID_POSITIONS` (same
  order: top, jungle, mid, adc, support, aram, mayhem, arena), so the
  first-match scan and the `role.len()` query slice are unchanged.
- `crates/companion-core/src/trends/route.rs` + `view.rs`, visibility (#134):
  narrowed to `pub(crate)` — `route_for`, `is_trends_route`,
  `encode_uri_component`, `CHAMPIONS_ROUTE`, `view::build`,
  `view::has_page_shape`, `view::has_no_series`, `view::description_count`.
  Proof: repo-wide search finds their only non-definition callers inside
  `trends/page.rs`; `parse_deep_link`/`DeepLink` stay `pub` (the app imports
  them), as do the view structs the app renders.
- `crates/companion-core/src/trends/view.rs`, `mode_key` deleted (#140): the
  call site now uses `crate::profile_history::row::mode_label(&context.mode, t)`.
  Proof: `row::mode_label` is the same five-arm map
  (RIFT/ARAM/MAYHEM/ARENA/other → `queue.*`) applied through the same
  translator closure the call site passed to `t(...)`.
- `crates/companion-core/src/trends/view.rs`, `template()` (#151): body now
  delegates to `crate::champs_model::replace_tokens(&t(key), &[(name, value)])`
  — a single-pair sequential replace-all, identical to the former
  `String::replace`.
- `crates/companion-core/src/trends/view.rs`, `rate_of` (#139 partial): body now
  delegates to `super::rate` after the `number()` read — the former inline
  `0.0..=100.0` filter and `trends::rate`'s finite-plus-range filter accept
  exactly the same `f64`s (NaN and infinities fail both).

## Deleted tests

none — no test was deleted, skipped or weakened. Round-1 `#[cfg(test)]` /
test-support gating already in place was left as found (verified, not rebuilt):
`TrendsController`, `default_context`, `game_length_label`,
`ChartSpec::layout`/`geometry`, `TrendsPage::restore`,
`TrendsPage::context`/`seq`, `POINT_HOVER_RADIUS`.

## Cross

- `rune_tabs` / `build_rune_page` visibility (#19): no caller outside
  `companion-core` exists (repo-wide search; only `rec_model.rs` re-exports
  them and `runes.rs` itself calls them). To narrow: in
  `crates/companion-core/src/rec_model/runes.rs` change both to `pub(crate)`,
  and in `crates/companion-core/src/rec_model.rs:57-60` drop
  `build_rune_page, rune_tabs` from the `pub use runes::{…}` list (or make that
  re-export `pub(crate)`). The `rec_model.rs` edit is outside this ticket.
- `legacy_element_writes` / `LEGACY_ITEMS_KEY` gating (#27): production callers
  none (only the unit test in `visibility.rs` and the boot harness in
  `crates/companion-core/tests/rec_model.rs:121`, which replays the JS start
  migration against the golden store). To gate: add
  `#[cfg(any(test, feature = "test-support"))]` to both items in
  `visibility.rs`, and cfg-gate their re-export in `rec_model.rs:63-64`
  (non-owned). Deleting them outright would break the golden harness, which
  also exercises live `DetailPage` behavior on the migrated store.
- `element_key` vs `prefs::keys::rec_elem` (#36): `prefs.rs:113` is
  `#[cfg(any(test, feature = "test-support"))]`, so the production
  `element_key` cannot delegate in a feature-less build. Fix centrally: ungate
  `rec_elem` in `crates/companion-core/src/prefs.rs`, then
  `element_key(elem) := crate::prefs::keys::rec_elem(elem)`. Third builder at
  `companion-app/src/champs/picker.rs:507` (`format!("recElem_{elem}_v1")`)
  and the inline `!= Some("0")` check at `picker.rs:510` should use
  `element_key`/`element_on` (#31).
- `ELEMENTS`/`TOGGLES` (#40): `companion-app/src/champs/picker.rs:452` repeats
  the eight element names next to their label keys. Derive the elem column
  from `companion_core::rec_model::ELEMENTS` (already `pub`) and keep only the
  label-key list beside it.
- alt-position set copies (#44): `companion-backend/src/recommendations/opgg.rs:399`,
  `companion-backend/src/recommendations/trends.rs:557` and
  `crates/companion-core/src/champs_model.rs:450` repeat
  `"ARAM" | "ARENA" | "MAYHEM"`. Route them through one shared test —
  `is_alt_game_mode(Mode::Rift, pos)` from core works for the backend callers;
  `champs_model` (same crate) can use a `pub(crate)` position test beside
  `alt_position` in `visibility.rs`.
- `hidden[7]` third site (#45): `crates/companion-core/src/rec_model/chain.rs:659`
  still writes `self.applied.hidden[7]`. Name it the same way (position of
  `"matchups"` in `ELEMENTS`) when that file is next touched by its owner.
- `format::grouped` vs `grouped_number` (#49): `format.rs:72` (en-only, `u64`)
  duplicates the en branch of `builds_model/view.rs:348 grouped_number`
  (`i64`, all languages). Unify in those non-owned files (mind the `u64`/`i64`
  width difference). `relative_time.rs` itself already delegates.
- Scoreboard fixture (#53): backend `scoreboard_probe.rs` `board()` and
  overlay `tests/panel_item_diff.rs` `geometry()` build the identical
  2560×1440 `ScoreboardGeometry`. Move one fixture behind core's
  `test-support` feature and call it from both; the backend dev-dependency
  feature flag is a manifest change (central).
- `extra_text` (#56): the five keys (`settings.startup.title/hint`,
  `settings.autoStart`, `settings.autoStart.webHint`, `settings.minimizeTray`)
  are absent from `assets/i18n.json` (verified by search). Add them in all
  four languages there, then delete `extra_text` in `settings_model.rs` and
  simplify the callers in `companion-app/src/settings/mod.rs:41`,
  `crates/companion-core/src/overlay_cards/model.rs:590` and
  `crates/companion-core/tests/settings_model.rs` (none owned here).
- `region_or_default` (#67): content rule is identical to
  `champs_model::rec_region`, but the owned copy returns `&str` and the
  canonical one `String`. Change the signature in `settings_model.rs` to
  `-> String` delegating to `rec_region`; the two app callers
  (`onboarding.rs:173`, `settings/app.rs:153`) already call `.to_owned()` on
  the result so they keep compiling, and the core test assertions compare
  against `&str` literals.
- `OPGG_REGIONS` (#70): `companion-backend/src/recommendations/normalize.rs:7`
  holds the same 13 region codes as core `REGIONS`
  (`settings_model.rs:486`) in a different order; `normalize_region` only tests
  membership. Test against the core codes from the backend file instead.
- Map labels (#71): `rec_model/head.rs:80-82` (canonical by path order) and
  `shell.rs:154-156` hold the identical mode→map match inline. Extract
  `pub(crate) fn map_label(mode: Mode) -> &'static str` in `head.rs`, use it
  there, and call it from `shell::banner_line`. `head.rs` is non-owned.
- Champion portrait builders elsewhere (#21, noted for completeness):
  `companion-backend/src/jungle_tracker.rs:1081` builds the same ddragon
  champion URL inline; `Assets::champ_icon_url` differs from the skills copy
  (meta_version fallback, no empty-slug guard, id lookup with JADE offset), so
  those sites stay separate readings unless their inputs are proven equal.

## Bugs

none verified. The one behavioral deviation found —
`trends::shared_mode` answers `UNKNOWN` for queue-less `PRACTICETOOL` on map
11 where `context::mode_with_map(None, …)` answers `RIFT` (#78) — is recorded
as RULE, not BUG: `trends.rs` documents the restriction to the queue-less
inputs the trends UI sends (a `queueId` never arrives there and
`normalize_context` rejects one), and no trends input path was found that
feeds `PRACTICETOOL` + map 11 into it, so a faulty result in production could
not be shown by reading the code. If such an input ever arrives, delegating
`shared_mode` to `mode_with_map(None, game_mode, map_id)` is the one-line fix
(plus a golden update).

## Checks for the orchestrator

- `scripts/gates.sh rust` (fmt --check, clippy `-D warnings`, tests in both
  workspaces). Points worth a look if anything trips:
  - `crates/companion-core/tests/trends_view.rs` imports `LINE_WIDTH` — it must
    still resolve through the core dev-dependency `test-support` feature, the
    same way `POINT_HOVER_RADIUS` already does from the same import list.
  - `trends/route.rs`: `role` in `parse_deep_link` is now `&&&str` from
    `VALID_POSITIONS.iter().find(..)`; `role.len()` / `role.to_uppercase()`
    rely on autoderef (mirrors the former `ROLES` iteration shape).
  - `trends/view.rs`: `rate` and `axis_bounds` added to the `super::` import;
    `origin`/`has_page_shape` still use the imported `truthy`.
  - `settings_model.rs` render: `&*text` on the `Cow` from `t(..)`.
  - `rec_model/runes.rs`: `pub use crate::profile_history::SHARD_ROWS` must
    satisfy both the local `SHARD_ROWS.iter()` use in `rune_shards` and the
    `pub use runes::{… SHARD_ROWS}` in `rec_model.rs`.
- `npm run verify` is not required for this ticket (pure `companion-core`
  logic, no markup/CSS/i18n changes), but the core golden tests
  (`tests/rec_model.rs`, `tests/trends_view.rs`, `tests/profile.rs`,
  `tests/settings_model.rs`, `tests/scoreboard.rs`) are the direct witnesses
  for the touched modules.
