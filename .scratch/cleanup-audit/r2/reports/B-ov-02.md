# B-ov-02 report

173 findings verified against the current code (repo-wide searches across all
six crates, `tests/`, tools and docs). Counts: DONE 20, ALREADY 3, FALSE 1,
RULE 12, CROSS 16, BUG 1, NOCHANGE 8, DUP 112.

## Done

- `crates/companion-overlay/src/cli.rs` — `keep_window_shown` gated
  `#[cfg(any(windows, test))]` (#5). Proof: only the `#[cfg(windows)]`
  apply/retry code and the `#[cfg(test)]` diagnostic test call it.
- `cli.rs` — deleted `LateShell::save_pref` (#7). Proof: the `Shell` trait
  default forwards `save_pref` to `save_panel_pos`, `LateShell::save_panel_pos`
  forwards to the inner shell, and a repo-wide search shows no `Shell` impl
  overrides `save_pref` (PipeShell, NoShell, preview/test shells all use the
  default), so the call chain is identical with the inner shell set or unset.
- `cli.rs` — doc fix (#11): the "Preview window: normal, opaque…" sentence sat
  on `preview_window_size`; it now documents `preview_builder`, and the stale
  "ticket 27 moves the real hardening here" phrase in `overlay_builder`'s doc
  is gone. Comments only.
- `cli.rs` — visibility (#33, #36, #39): `reassert_root_visibility` pub →
  pub(crate) (callers: cli.rs retry tick and crate-internal `selftest.rs`
  only); `Args`, `parse_args`, `preview_builder`, `preview_window_size` →
  private (module-local only, verified by search); the
  `pub(crate) use` of `is_glow_initialisation_error` through `cli` split into
  a plain `use`, keeping `RendererChoice` pub(crate) for `selftest.rs`.
- `crates/companion-overlay/src/gate.rs` — `PanelGate::switch_on` delegates to
  `companion_core::overlay_cards::registry::read_switch` (#58): default-on is
  `stored != Some("0")`, opt-in is `stored == Some("1")`, identical for every
  stored value and panel.
- `gate.rs` — `Panel::freshness` and `WallObservation::age_ms` narrowed to
  pub(crate) (#69, #70). Proof: only gate.rs itself calls them; no test or
  other crate calls `.freshness()`/`.age_ms()`.
- `crates/companion-overlay/src/hydration.rs` — `Call::args` collapsed to one
  `serde_json::json!({})` (#71): all three `Get*SnapshotArgs` in
  companion-ipc are empty structs, so `to_value` produced `{}` on every branch.
  `Call::command` → private and `OpenCalls::len` → private (#70, #73): only
  `send()`/`is_empty()` in the same file call them; integration helpers use
  `is_empty`, never `len`.
- `crates/companion-overlay/src/layout.rs` — `DEFAULT_PANEL_SIZE` narrowed to
  pub(crate) (#94): only `app.rs` (same crate) reads it; no test does.
- `crates/companion-overlay/src/panels/augment_badges.rs` — (#124, #128):
  `plate_width`/`plate_rect` deleted in favour of one private `width_of(ui,
  badge, &lines)`; `origin_of` made private (only `WindowWatch::observe` and
  `plates` in the same file call it). `paint_plate` now builds `lines_of`
  once (previously once inside `plate_width` and again for the labels) and
  `paint()` hoists `Colors::from_theme`/`Faces::of` once per frame instead of
  per plate. `tone` stays `pub`: `tests/panel_augment_badges.rs:880` calls
  `augment_badges::tone`.
- `crates/companion-overlay/src/panels/heatmap.rs` — `image` made private
  (#148): only `HeatTexture::get` in the same file calls it.
- `crates/companion-overlay/src/move_mode.rs` — `HINT_PREFIX` narrowed to
  pub(crate) (#148): only `app.rs` reads it from another module.
- `crates/companion-overlay/src/panels/item_diff_scoreboard.rs`:
  - `row_order` wrapper deleted, inlined as `view.rows.iter().take(5)` at its
    single call site, order comment kept there (#155).
  - `placement()` computes `row_y` once instead of repeating
    `board.rows[i].y + 22.0 * scale` in three arrays (#166).
  - duplicated literals `Color32::from_rgba_unmultiplied(1, 10, 19, 217)` and
    `Color32::from_black_alpha(179)` in `text()`/`difference()` replaced by
    `OUTLINE`/`SHADOW` consts with the same values (#159).
  - `difference()` reuses the galley it already laid out to measure the label
    width via the new `paint_galley` helper instead of `text()` laying the
    same string out a second time (#163); font, size and colour inputs are
    identical, so the painted result is unchanged.
  - unit test renamed `differences_use_raw_values_and_point_toward_the_richer_half`
    → `delta_points_toward_the_richer_half` (#171); it only asserts `delta()`
    mapping. No other file references the old name.

## Deleted tests

none (one test renamed in `item_diff_scoreboard.rs`, assertions unchanged)

## Cross

- Lock-poison idiom (#13): 18 sites in `cli.rs` still spell
  `.lock().unwrap_or_else(|poisoned| poisoned.into_inner())`.
  `companion_backend::lock_ext::LockExt` (`lock_recover`) is pub, but
  `companion-overlay` does not depend on `companion-backend` and manifests are
  off-limits here. Central fix: move `LockExt`/`RwLockExt` to
  `companion-core` (or add the backend dependency), then replace the 18 sites.
- Preview fixtures (#20, also the BUG below): thread `args.fixtures` into
  `preview_window_size` in `cli.rs::run` and load `PreviewRuntime` once,
  passing it to both `preview_app` and the size computation.
- `PanelDrag::start` bool (#40): change the return type to `()` in
  `drag.rs`, drop the result in `app.rs:781`, and rewrite the two assertions
  in `tests/drag.rs:21,93`.
- PanelGate pass-through names (#47): delete `hold_visible`/`evidence_left`;
  `minimap.rs:82,97` calls `hold_open`, `bridge_frame.rs:77-78` calls
  `remaining`; both private helpers become pub(crate).
- Test-only pub surface in companion-overlay needs a `test-support` feature
  (then gate, mirroring companion-core): `PanelGate::timers_visible` (#48,
  tests/gate.rs), `icons::decode_png` and `backend_pipe::startup_into` (#78),
  `PulseClock::started_ms` plus `RingClock::observe` bool (#88,
  tests/panel_jungler.rs / panel_jungle_route.rs, and stop discarding the bool
  in app.rs:1260), `Retained::apply` (#118, tests/move_mode.rs),
  `Placement`/`placement`/`number` in item_diff_scoreboard (#172,
  tests/panel_item_diff.rs).
- Hold resolution (#52, #53): companion-core has two resolvers
  (`prefs::hold_config_for` over the typed `OverlayHold`, and
  `overlay::panels::hold_config_for` over raw JSON with the itemdiff always-hold
  exception) plus the private test-support `panel_hold_visible` over a
  String-mode `HoldConfig`. Unify types/visibility in companion-core, then the
  gate can delegate.
- Safe-integer/TTL constants (#55, #60): `MAX_SAFE_INTEGER` in core
  `overlay/mod.rs` is pub(crate); publish it (and `js_safe_integer`) from
  companion-core and use it in `gate.rs`/`store.rs`. The 1200 ms evidence TTL
  exists as Duration (gate), u64 (backend, twice) and f64 caps (core); publish
  one companion-core constant and convert at the edges.
- `ring_animates` (#85): delete it and use `OverlayState::animates()` at
  `app.rs:1259`; update `tests/panel_jungle_route.rs:261-272` and
  `tests/jungle_route_replay/mod.rs:191`.
- `demo_panel` (#103): delete the function in `lib.rs` together with
  `tests/smoke.rs` (its only caller).
- Item-diff background (#152): `overlayBackground_v1` has no writer anywhere
  in the repo (only the read in `app.rs:1288`). Remove the read in app.rs, the
  `background` parameter of `paint()`, and the full/subtle rendering in
  `item_diff_scoreboard.rs` together.
- Item-diff GOLD (#160): `GOLD` is `Theme.gold` (#c8aa6e) but `paint()` takes
  no theme; pass `ctx.theme.gold` from `app.rs:1276` and delete the const.

## Bugs

- #20 (preview window size ignores `--fixtures`): `preview_window_size` in
  `cli.rs` calls `preview::fixtures_dir(None, …)` and loads `PreviewRuntime`
  a second time, while `preview_app` honours `args.fixtures`. Trigger:
  launching the overlay with `--preview <scenario> --fixtures <dir>` where
  `<dir>` differs from the source-tree fixtures. Effect: the scenario plays
  from `<dir>` but the window is sized from the default fixtures (or the
  1920×1080 fallback), not from the given directory. Not fixed here because
  correcting it changes window-size behaviour (rule 4) and needs the runtime
  load restructured in `run()`.

## Checks for the orchestrator

- `cargo check `/`clippy -D warnings` for companion-overlay (both workspaces'
  gates per CLAUDE.md): watch for unused imports after the changes —
  candidates checked by search: `Mutation` in cli.rs (still used by
  PipeShell/LateShell), `Theme` in augment_badges.rs (still used by
  `tone`/`Colors::from_theme`), `Value` in hydration.rs (still used).
- `cargo test` for companion-overlay, especially: `tests/gate.rs`
  (switch_on table), `tests/hydration.rs` + `tests/common/wire_host.rs`
  (snapshot calls, `json!({})` args), `tests/layout.rs`, `tests/move_mode.rs`,
  `tests/panel_augment_badges.rs` (tone at :880 still pub), `tests/heatmap.rs`,
  `tests/panel_item_diff.rs`, `tests/drag.rs`, `tests/smoke.rs` (still present;
  demo_panel untouched per #103 CROSS).
- `scripts/gates.sh rust` plus, since cli.rs behaviour-adjacent code changed
  only in visibility/comments, a manual `--preview` smoke run is enough for the
  doc/visibility edits; the `--fixtures` bug above remains open for central
  handling.
