# A-core-10 report

Verdicts: 161 rows in `.scratch/cleanup-audit/r2/verdicts/A-core-10.tsv`
(DONE 16, ALREADY 12, FALSE 2, RULE 4, CROSS 13, NOCHANGE 5, DUP 109, BUG 0).
Code diff in the seven owned files: 142 insertions, 154 deletions
(`git diff --numstat` over the owned paths). No test was deleted.

## Done

- `overlay_cards/preflight.rs` — `Row.count` changed from `Option<usize>`
  to `usize` and the `"undefined"` fallback in `Row::text` deleted (#1).
  Proof of identical output: the only `count: None` row is the fullscreen
  row, and its keys `settings.preflight.fullscreenOk` /
  `fullscreenWarn` contain no `{n}` in en/de/es/ko (verified in
  `assets/i18n.json`); every other row always carried `Some(n)`.
  Also `Row.warn`, `Row.key` and `Preflight.will_show` narrowed from `pub`
  to private (#4): repo-wide search finds no reader outside this file
  (app/model use `chip_class`/`chip_key`/`result_*` and the still-pub
  `change_hidden`).
- `overlay_cards/preview.rs` — `live_build`/`settings_build` merged into
  `build_for(store, champion)` (#31); both wrappers keep their champion
  source (`live_champion` vs `current_champion_name(store)`), same
  `active_build` call.
- `overlay_cards/preview.rs` — `favorite_name` now delegates to
  `live_board::panel::favorite_build` (#33) instead of copying the
  perChamp/builds/fav lookup. Identical for every input: missing member,
  non-object builds/containers and non-object entries all read falsy in
  both (`truthy_opt(build.get("fav"))` vs old `truthy(&build["fav"])`
  where a missing index yields `Value::Null`). The now-unused
  `js_value::truthy` import was removed with it. Note:
  `builds_model::favorite_index` is a private `fn`, so it was never
  callable from here; the canonical reachable copy is live_board's.
- `overlay_cards/preview.rs` — deleted the empty-key `"Tab"` fallback in
  `target_of` (#38): `HoldDoc::config` goes through
  `overlay/panels::hold_config_for`, which already maps a missing or
  empty key to `"Tab"`, so `config("panel").key` can never be empty and
  the branch was unreachable.
- `overlay_cards/registry.rs` — deleted `Proxy::target_id` and its three
  literals (#49). Zero readers repo-wide: companion-app
  `settings/overlay/fullscreen.rs` reads `id/key/class/described_by`
  and zips a parallel `ConfigAction` array; the core golden test builds
  its JSON from `id/key/class/described_by` only. `Proxy` is not
  serialized, and no code constructs a `Proxy` outside `FULLSCREEN`.
- `overlay_cards/relic.rs` — `safe_revision` delegates to
  `crate::overlay::js_safe_integer`; the local `MAX_SAFE` const is
  deleted (#70). Identical acceptance: both require a finite number
  with `fract() == 0.0` in `0.0..=9007199254740991.0` (`-0.0` included
  in both), and the value fits `i64` unchanged.
- `overlay_control.rs` — `is_safe_integer` delegates to
  `crate::overlay::js_safe_integer(&Value::Number(value.into()))`
  (#90); the literal is gone. `validate()` outcomes are identical for
  every `i64`: positives above 2^53-1 round to f64 values still above
  the bound, and the sole caller separately rejects `revision < 0`.
- `pet.rs` — `astar` and `largest_region` share `for_each_neighbor`
  (#106): same row-major (`dy`, then `dx`) visitation order, same
  in-bounds/walkable filter, same diagonal corner rule (both orthogonal
  cells walkable). In `largest_region` the `seen` marking still happens
  only for neighbours passing the diagonal rule, exactly as before.
- `pet.rs` — `Grid::build` footprint queries go through
  `footprint_blocked(margin, height)` (#113) and the pixel-to-cell range
  conversion is shared as `cell_range(start, end, limit)` between the
  blocked-marking loop and `area` (#119). All arithmetic expressions are
  unchanged, including the hard footprint height `14.0 + HARD_M + 1.0`
  vs soft/quiet `14.0 + 2.0 * margin`.
- `pet.rs` — `hour_override` and `pet_off` share `query_pairs`
  (`split_once`) (#117): bare `pethour`, `pethour=12`, `pet=off`,
  `pet=off=x`, `pet` without `=` and repeated leading `?` all keep
  their previous results.
- `pet.rs` — `Gesture::name` gated `#[cfg(test)]` (#98): only the unit
  tests in this file call it (repo-wide search; companion-app tests use
  `Gesture` variants/`steps()` but never `.name()`). `next_gesture` was
  already `#[cfg(test)]`. Also `stands()` narrowed `pub` -> private:
  its only caller is `cover()` in this file; no `pet::stands` exists
  anywhere else.
- `prefs.rs` — deleted `WriteCommand::key()` (#136): zero callers
  repo-wide (all consumers match the `Set`/`Remove` variants directly);
  `WriteCommand::command()` kept.
- `prefs.rs` — gated `LoadingCalibration` re-export and
  `RelicTrackerSettings` with `#[cfg(any(test, feature = "test-support"))]`
  (#150, #160): the only users are `crates/companion-core/tests/prefs.rs`
  (lines 378ff and 410), and companion-core's dev-dependency enables its
  own `test-support` feature for the integration tests. No product code
  in any crate references either name.

## Deleted tests

none — no test was deleted, skipped or weakened. Items that remain are
kept reachable for tests through the existing `test-support` feature or
`#[cfg(test)]` (has_details, storage_switch, highwater, dispose,
grass_after/second_offer/hour_override/anim_restored_keeps_reduce,
set_bool/set_json, rec_elem — all already gated before this ticket).

## Cross

- #7 (preview): `PreviewState::cycle` still returns `bool`; the sole
  caller `overlay_cards/model.rs:181` ignores it. Change `cycle` to
  return `()` there (drop the `true`/`false` returns, keep the
  `can_cycle = false` assignment) in `overlay_cards/model.rs`.
- #19 (preview icon_url): `preview::icon_url` is semantically the
  `Assets::icon_url(id) || Assets::item_icon_url(id)` chain — verified
  against `assets_url.rs:296-325` including the version fallback
  (`ItemDb::version()`/`item_version()` already filter empty strings,
  so the preview fallback closure matches `fallback()` exactly) — but
  it operates on `ItemDb`, which exposes neither an icon method nor an
  `Assets`. Add `pub fn icon_url(&self, id: i64) -> Option<String>` to
  `ItemDb` in `crates/companion-core/src/items/db.rs` with the current
  preview body, then delete preview's copy and its `CDN` const.
  (`overlay/next_buy.rs` has a third copy that genuinely differs: it
  requires the item row and a non-empty `asset_version`, with no
  db-level version fallback.)
- #22/#23 (preview percent/component row): the
  `(gold / net * 100.0).clamp(0.0, 100.0)` formula and the
  component-row painting (`pct`, `live.componentOwned` /
  `live.buyable` / `live.goldToGo` texts) also live inline in
  `live_board/next_buy.rs:186,233`. Extract a `pub(crate)` percent
  helper (e.g. in `build.rs`) and a shared component-painting fn there;
  preview and next_buy both call it. Types differ today
  (`PaintedComponent.now: i64` vs `ComponentRow.now: String`,
  `grouped_number` vs `locale_number`), so the unify step must decide
  the shared shape in `live_board/next_buy.rs` first.
- #39 (preview legal): `legal()` is byte-identical to
  `live_board/next_buy.rs:112`, but that copy is a private `fn`. Make it
  `pub(crate)` in `live_board/next_buy.rs` and delete preview's copy
  (call sites: `gold_target`, preview `draw`).
- #73 (relic constants): `heal:1..4` / `wiki-beam-2.5s` literals also
  appear in `companion-overlay/src/store.rs` (`accepted_relic_revision`
  around line 1611). Export `pub const` row-id/assumption values from
  core `overlay_cards/relic.rs` and use them in both crates.
- #80/#89 (overlay_control types): three `{enabled, revision}` types —
  core `OverlaySnapshot` (`i64`, serde camelCase), ipc
  `OverlayControlPayload` (`u64`, `companion-ipc/src/payloads.rs:96`),
  backend `OverlayControl` (`companion-backend/src/state.rs:33`).
  Unify centrally: alias the ipc/backend types to the core type (or
  move the type) in `companion-ipc` + `companion-backend`, keeping the
  wire JSON identical.
- #97 (pet Grid.quiet): no production reader, but
  `crates/companion-core/tests/pet.rs:113` asserts `grid.quiet.len()`
  in its golden record. Delete the `quiet` field, its computation in
  `Grid::build`, and that test output field together (test file not
  owned).
- #111/#115 (pet cell_of copies): delete the local `cell_of` in
  `crates/companion-core/tests/pet.rs:264` and call `pet::cell_of`
  (identical body). The companion-app test-local `cell_of`
  (`companion-app/src/pet.rs:3460`) differs (returns `usize`, no bounds
  check) and stays or changes separately.
- #120/#128 (pet Drawing fields): `bubbles/e1/e4/e6/horizon` are read
  only by tests (`core/tests/pet.rs:156-187`, app `#[cfg(test)]`
  `presentation()`); product code reads only `Drawing.mode`
  (app `pet.rs:229`). Delete the five fields from `Drawing` +
  `drawing()`, and update those tests to assert on the `Settings`
  inputs / `mode` only (test files not owned).
- #135 (prefs wire types): `RemoteChange`/`WriteCommand` in core vs the
  ipc payload types. Unify centrally in `companion-ipc`/`companion-backend`
  (the types cannot move core -> ipc: ipc depends on core).
- #143/#145/#146/#148 (prefs BuildHotkeys): `normalized()` is already
  shared by `overlay/next_buy::build_hotkeys`, but
  `overlay_cards/hold.rs:101 build_hotkeys` reimplements the
  equal-next rule on the raw stored string. Replace its body with
  `BuildHotkeys { previous, next }.normalized()` (field salvage from
  `Value` stays as is) in `overlay_cards/hold.rs`.
- #152 (prefs opacity parsing): `overlay_cards/model.rs:610
  opacity_percent` inlines trim/parse/filter. Replace its body with
  `store.get_number(K::OVERLAY_OPACITY_V1).filter(|v| *v != 0.0 && v.is_finite()).unwrap_or(55.0)`
  in `overlay_cards/model.rs` — final values identical for empty
  (None -> 55), whitespace-only (get_number gives 0.0 -> filtered ->
  55), `inf`/`NaN` (filtered -> 55) and normal numbers.

## Bugs

none verified. Candidates checked and not proven faulty: the
prefs-vs-panels `HoldConfig` itemdiff divergence (#140, RULE — the
stored value that would trigger it cannot be produced through the
settings write path, and the two copies intentionally use different
input shapes), the preview-vs-next_buy icon-url divergence (#19,
different subsystems/catalog states), and `Stride::Walk1/Walk3`
sharing Stand legs (#121, `dy` differs in `pose_art`; frames are
pinned by the golden sprite tests).

## Checks for the orchestrator

- `cargo fmt --all -- --check` in both workspaces (new code was
  hand-formatted; `pet.rs` footprint lines and the `query_pairs`
  closure are the likeliest rewrap candidates).
- Root workspace: `cargo clippy --all-targets --all-features -- -D warnings`
  and `cargo test` for companion-core — especially `pet` (Grid/astar/
  largest_region/presence/gesture tests), `prefs`, `overlay_cards`,
  `profile` (overlay_control golden replay uses the gated `dispose`),
  and the core integration tests that rely on `test-support`
  (`tests/pet.rs`, `tests/prefs.rs`, `tests/overlay_cards.rs`).
- App workspace (`crates/companion-app`): clippy + tests — especially
  `overlay_preview`, `overlay_ssr`, `overlay_chains`, and the pet
  tests (frame/gesture/`pet_off` behavior; the gated `Gesture::name`
  is not used there).
- Overlay crate: clippy + tests (`gate` hold tests, `store` relic
  snapshot tests) since `js_safe_integer` now also serves
  `overlay_control` and relic validation.
- Frontend gate per repo rules if preview markup is touched by the
  cross items later (`npm run verify`); this ticket changed no markup,
  i18n keys, storage keys or wire shapes.
