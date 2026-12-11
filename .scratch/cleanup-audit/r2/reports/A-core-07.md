# A-core-07 report

Owned paths: `crates/companion-core/src/overlay/jungler.rs`, `jungler_page.rs`,
`loadscreen.rs`, `minimap_layer.rs`. All edits are inside these four files.
Verdicts: `.scratch/cleanup-audit/r2/verdicts/A-core-07.tsv` (172 lines).

## Done

- `jungler.rs` — `DEFAULT_CONFIG`: deleted the tuple constant; `build_config`
  now inlines `15.0`. Proof: repo-wide `rg DEFAULT_CONFIG` showed exactly one
  read (`.3` at the former line 147); the `"enabled"` head contradicted the
  actual default `false` in the same literal.
- `jungler.rs` — `derive_jungler_status`: removed the redundant
  `j.get("location") != Some(&Value::Null) &&` conjunct; the remaining
  `is_some_and(|v| !v.is_null())` already implies it, identical for every
  value (missing / null / non-null).
- `jungler.rs` — visibility: `blob_specs`, `heatmap_plan`, `minimap_css_rect`,
  `next_heat_deadline_ms`, `sighting_strip` narrowed `pub` -> `pub(crate)`.
  Proof: no use outside `companion-core/src` in any crate (src or tests);
  production callers are `jungler_page` (`pure::…`) and the gated `dispatch`
  in the same file. Kept `pub` where verified external: `derive_jungler_status`
  (companion-app), `active_until_options` (app + core), `ACTIVE_UNTIL_RANGE`
  (backend), `build_config`/`normalize_config`/`validate_snapshot` (core
  integration tests `overlay_cards.rs`, `overlay_callouts.rs`).
- `jungler.rs` — `fade_plan`: deleted the gated copy `HEAT_FADE_MS`; the two
  uses now read `super::jungler_page::FADE_MS` (already `pub`, same 350.0).
- `jungler_page.rs` — `Clocks`: deleted the local struct; the module now
  `pub use super::jungle_route::Clocks`. Identical fields and derives
  (`Clone, Copy, Debug, PartialEq`); the `jungler_page::Clocks` path is
  preserved for `companion-overlay/src/store.rs` (`Clocks as JunglerClocks`)
  and `companion-core/tests/overlay_jungler_page.rs`.
- `jungler_page.rs` — `whole()`: deleted; all four call sites now call
  `crate::format::js_number_string`, whose body is the identical
  `format!("{value}")` (including `-0`, `NaN`, infinities).
- `jungler_page.rs` — `Canvas.dpr`: field and its single write in `Fade::draw`
  removed. Proof: `rg "Canvas \{"` finds only the definition and that one
  construction; no `.dpr` read on `Canvas` anywhere (overlay `HeatTexture`
  reads `size`/`blobs` via `compose`/`image` only).
- `jungler_page.rs` — `Fade::draw` blob clone: the `blobs.clone()` for
  `record()` now runs only when `self.log.is_some()`. `record()` discards the
  draw when no log is set, so recorded commands are unchanged; in the shipped
  build (`record`/`take_draws` are test-support gated) the clone is skipped.
- `jungler_page.rs` — `Hydration.connecting`: field removed. `connect()` now
  guards on `wanted || in_flight.is_some()`. Equivalence: `connecting` was
  true exactly while a request was wanted or in flight — set only in
  `connect()` together with `wanted`, cleared only in `hydrated()` together
  with `in_flight`; and `wanted` can never become true while in flight
  because `connect()` returns early in both formulations. All transitions
  checked against the three former write sites (`rg connecting`).
- `jungler_page.rs` — `Tracker::receipt_key`: sighting key
  `"{session}|{timestamp}"` extracted and used by both `note_sighting` and
  `sighting_received_at`. The probability receipt intentionally not merged:
  it keys on frame equality and uses `FRAME_LIFETIME_MS`, not a string key.
- `jungler_page.rs` — `heatmap_context()`: the `json!` context for
  `heatmap_plan` is built once (same five keys/values) and used by
  `describe_tracker` (moving=false, allowed=true) and `render_heat`
  (env gates).
- `loadscreen.rs` — `Controller::generation()` / `revision()` and
  `FieldKind::title_key()` / `class()`: gated with
  `#[cfg(any(test, feature = "test-support"))]`. Proof: repo-wide searches
  find readers only in `companion-core/tests/loadscreen.rs`; no production
  caller in overlay/app/backend (overlay store uses `Controller` via
  `receive`/`render` only). `companion-core` dev-dependency enables
  `test-support` for its integration tests, so the test still compiles.
- `loadscreen.rs` — `RecentResult`, `ChampKda`, `Player`: narrowed from
  `pub` structs with `pub` fields to module-private structs with private
  fields. Proof: `rg "loadscreen::(Player|RecentResult|ChampKda)"` finds no
  external use in any crate; the types are only deserialized inside
  `Controller::receive` and read by this module's own `impl Player`.
- `loadscreen.rs` — geometry predicate (findings #111/#124): extracted
  `unsupported_geometry(env)` used by both `layout()` and the `render()`
  diagnosis (same two conditions, same order of evaluation). `layout()` no
  longer takes the unused `&self`; it now records `own_index` in the private
  `Layout` struct (found by the existing enumerate/filter uniqueness check),
  and `render()` reads `players[layout.own_index]` instead of searching for
  the own player a second time. `team_order` retained: `render()` indexes
  rows through it.
- `minimap_layer.rs` — `Origin`: deleted the local struct; the module now
  `pub use super::augments::Origin` (identical `x/y/scale` fields and
  `Clone, Copy, Debug, PartialEq` derives). The minimap-specific
  `valid()`/`to_css()` methods are kept as an inherent `impl Origin` block in
  this module (same crate), so `minimap_layer::Origin`, `Origin::valid` in
  `jungle_route.rs`/`store.rs`, and struct literals in overlay tests are
  unaffected.
- `minimap_layer.rs` — `heal_context_allowed`: replaced the hand-written
  Map12 predicate with
  `timeline::context_allowed(live) && timeline::map_allowed(live, 12.0)`.
  Proof of equivalence: `timeline::context_allowed` on Map12 is exactly
  mode ARAM/KIWI + `BRIDGE_QUEUES` (same const, imported by timeline from
  `timers`) + Default terrain; both Map11 and Map12 cannot hold at once, and
  the added `map_allowed(12)` fence makes the old Map11 branch unreachable,
  matching the old body for every input.
- `minimap_layer.rs` — `unit_point`: body now delegates to
  `super::unit_point` (`overlay::unit_point`, `pub(crate)`). Equivalence
  checked: non-object, missing field, non-number field, non-finite and
  out-of-range coordinates all yield `None` in both; extra fields ignored by
  both. `valid_unit(&Point)` stays: the overlay helper takes a `Value`.
- `minimap_layer.rs` — visibility narrowed to `pub(crate)`: `js_number`,
  `client_rect`, `resolve`, `layout_key`, `legacy_reference`, `targets`,
  `target_label`, `Calibrations::saved_with`, `Reference`, `ManualTimer`;
  `Reference::anchor` made private (only this module calls it, verified by
  `rg "\.anchor\("`). Proof: no use in companion-overlay/app/backend/ipc
  (src or tests) for any of these names via `minimap_layer::`; same-crate
  callers are `minimap_tool`, `jungle_route` and this module. Kept `pub`
  where verified external: `MARKER_CAP` and `bridge_payload`
  (`companion-overlay/tests/bridge_frame.rs`), `CALIBRATION_KEY`
  (overlay `bridge_frame.rs`/`minimap.rs`), `Calibrations::{read,table,
  corrupt}` (overlay store/tests), `Origin`, `FrameGates`,
  `MinimapController`, `MarkerBadge`, `LayerView`/`LayerHost` (overlay).

## Deleted tests

none — no test was deleted, skipped or weakened. The gated accessors above
remain available to tests through the existing `test-support` feature.

## Cross

- #17/#18/#20/#21 (`finite`/`num` in `jungler.rs`): make
  `finite` and `num` in `crates/companion-core/src/overlay/jungle_route.rs`
  `pub(crate)`, then delete the copies in `jungler.rs` and call
  `super::jungle_route::{finite,num}`. `obj` has no canonical copy yet.
- #24 (config bounds 10–300): expose the lost-after bounds as `pub` consts in
  `jungler.rs` (central widening) and replace the literal check in
  `companion-backend` (`jungle_tracker.rs` config validation).
- #35/#37 (MIA 45 s): make `MIA_DANGER_SECONDS` in `jungler.rs` `pub`
  (central) and delete the private copy in
  `crates/companion-app/src/live/jungle_card.rs`, using
  `companion_core::overlay::jungler::MIA_DANGER_SECONDS`.
- #54 family (`fill`/`tr`): make `jungler_page::fill` `pub(crate)`
  centrally; delete `format`/`tr` in
  `crates/companion-core/src/overlay_cards/jungle.rs` and call the shared
  `fill` (their `tr` already delegates to `format(&t(key, lang), …)`).
- #65 family (`is_game_live`): add a `pub(crate)` helper (or `pub(crate)`
  `GAME_STALE_MS`/`LIVE_STATUSES`) in `jungler_page.rs` centrally; delete the
  private copies in `overlay_cards/jungle.rs` and call the shared helper.
- #122 (loading modes): add `pub const SUPPORTED_MODES` in `loadscreen.rs`
  (central) and replace the literal list at
  `companion-backend/src/loadscreen_manager.rs:1460`.
- #165 (`FrameGates::of` visible): add a `visible` parameter to
  `FrameGates::of` in `minimap_layer.rs` and pass `!minimap.window_hidden`
  at the sole production call site,
  `crates/companion-overlay/src/minimap.rs` (currently overwrites
  `frame.visible` right after the call); update the `open()` test helper in
  `minimap_layer.rs` accordingly. Not done here because the call-site edit
  is outside the owned paths and a signature change alone would break it.

## Bugs

none verified in the owned files. Two near-misses were checked and are not
bugs: `to_fixed_1` in `loadscreen.rs` matches JS `toFixed(1)` including
negative odd-quarter ties (`-2.25 -> "-2.2"`), unlike `format::js_fixed`
(which is why they were not merged); and `Hydration.connecting` removal is
transition-equivalent (see Done).

## Checks for the orchestrator

- Both Rust workspaces: `cargo fmt --all -- --check`, clippy `-D warnings`,
  `cargo test` — in particular `companion-core/tests/loadscreen.rs`
  (gated `generation`/`revision`/`title_key`/`class` must resolve via the
  dev-dependency `test-support` feature), `tests/overlay_jungler_page.rs`
  (`jungler_page::Clocks` re-export, `Canvas` without `dpr`,
  `record`/`take_draws` oracle cases), `tests/overlay_b.rs` (jungler
  `dispatch` golden cases incl. `fadePlan`), and the overlay-crate tests
  `bridge_frame.rs` (`MARKER_CAP`, `Marker` literal) and
  `minimap_replay` (badge fields) to confirm the kept-`pub` surface.
- `scripts/gates.sh rust` covers fmt/clippy/tests of both workspaces.
- No build, test, lint or format was run by this agent (per ticket).
