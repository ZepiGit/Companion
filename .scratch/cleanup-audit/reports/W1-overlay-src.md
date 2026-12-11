# W1-overlay-src report

Owned paths edited: `crates/companion-overlay/src/**` except `bridge_frame.rs` (untouched).
All deletions re-verified with repo-wide `rg` (all crates, `tests/`, `tools/`, `scripts/`)
after the edit. No builds/tests/linters were run (ticket rule 8); line counts are
`git diff --numstat` for the touched files.

## Done

- **C-06 (overlay items)** — `app.rs` (−41/+10): deleted `replace_state` and `default_plate`
  (each had exactly one hit repo-wide: its definition; `default_plate`'s "for the snapshot
  test" comment was stale). `backend_pipe.rs`: deleted `STARTUP_COMMANDS` (one hit).
  `catalog.rs` (−18/+4): deleted `fail_load` and `Claim::fail` (only caller of `fail` was
  `fail_load`; only hit of `fail_load` was its definition), merged the doc into
  `fail_reported`.
- **C-37** — `backend_pipe.rs` (−76/+2): deleted `impl Backend for PipeBackend`,
  `EventAdapter`, `closed_stream` and `PipeBackend::startup()`, plus the now-unused
  imports (`Future`, `Backend`, `AppEvent`, `EventStream`, `futures_core::Stream`).
  `startup_into` kept (used by `tests/hydration.rs`, `tests/integration.rs`).
  Proof: `cli.rs:846` uses only `PipeBackend::connect` + `session()`; no generic
  `Backend` use of `PipeBackend` anywhere. Module doc updated to drop the stale
  "Backend seam" wording.
- **C-52 (partial, see Skipped)** — `app.rs`: fallback arm `_ => paint_panel_at(...)`
  replaced by `_ => {}` with a why-comment; `paint_panel_at` deleted (−17 lines);
  `PanelModel` parameter removed from `Models::paint`, its local `let model`, and all
  three call sites (the only callers iterate `Panel::MOVABLE`, `gate.rs:71`, exactly the
  six explicitly matched panels). `panels::paint`/`PanelModel` kept — see Needs another area.
  `demo_panel` untouched.
- **C-23 `lay_out`** — `panels/jungle_route.rs` (−26/+1) and `panels/jungler.rs` (−36/+4):
  deleted both byte-identical `lay_out` copies; new shared `panels/text.rs` (+31) holds the
  one implementation. `panels/heatmap.rs` `text()` now delegates to it with
  `f32::INFINITY`/`false`, which builds the identical job (wrap defaults).
- **C-23 bold fallback** — new `theme::mono_bold(ctx)` (= `installed_or(ctx, BOLD_FAMILY,
  Monospace)`, provably the same branches as the copied `if has_bold {...} else {Monospace}`).
  Replaced in `app.rs` `hint_job`, `jungler.rs` (local `bold()` deleted, 2 call sites),
  `wards.rs` `title_font`, `timers.rs` `text()`, and `skills.rs` (cached `has_bold` bool in
  `plan()` became one `mono_bold` computation passed by reference; output identical).
  Not replaced where the fallback differs — see Skipped.
- **C-23 `Colors::css()` hex literals** — `theme.rs` gained five `pub(crate)` constants
  (`CSS_PLATE_BORDER` `#262626`, `CSS_MUTED_TEXT` `#8c8c8c`, `CSS_ICON_BORDER` `#2A2A2A`,
  `CSS_BRIGHT_TEXT` `#ffffff`, `CSS_SOFT_TEXT` `#e6e6e6`). The three `Colors::css()`
  tables (`skills.rs`, `next_buy.rs`, `timers.rs`) now spell those values via the constants;
  values unchanged, so the legacy-CSS pinning tests see the same colours.
- **C-23 (bonus, same class)** — `theme.rs`: `league_sans` and `css_mono` now delegate to
  the existing `installed_or` helper instead of hand-copying its body (−10 net).
- **DUP-cross-crate-muse-p5:F9 (identical child builder ×3)** — `augment_badges::child`,
  `next_buy::row_ui` and `wards::child_ui` were the identical one-liner
  `ui.new_child(UiBuilder::new().max_rect(rect).layout(layout))`. All three deleted;
  `panels::child_at` in `panels/mod.rs` (+7) is now the single implementation and the
  8 call sites use it. No id salt on any of the three, so egui ids are unchanged.
- **DUP-cross-crate-sol-p5:F10 (wall clock ×2)** — `preview::system_wall_ms` deleted;
  `preview.rs` now uses `crate::store::unix_now_ms` (made `pub(crate)` in `store.rs`),
  the byte-identical body. (−9/+1 preview, 1 line store.)
- **DC-ov-a-kimi-p2:F1 (dead half)** — `next_buy::plate_size` deleted: zero references
  repo-wide (production uses `plate_size_with`; no test calls it). Its doc merged into
  `plate_size_with`. `next_buy::paint` kept (test caller, see Needs test-support feature).
- **DC-ov-a-kimi-p2:F3 (dead half)** — `Parsed::typed()` deleted from `store.rs`:
  `rg '\.typed\(\)'` over crates/tools/scripts/tests = 0 hits. The `typed` field stays
  (read internally by the `parse` impls).
- **DC-ov-a-muse:F5 (verified half)** — `theme::install_fonts_with` narrowed
  `pub` → `pub(crate)`: repo-wide only caller is `install_fonts` in the same file.
  `install_fonts` itself kept (integration tests, see below).
- **DC-ov-b-muse:F4 / DC-ov-a-muse:F7 (verified samples)** — narrowed to private after
  repo-wide grep showed no external use: `gate::EVIDENCE_TTL` (only `gate.rs` itself;
  tests mention `EVIDENCE_TTL_MS` only in comments) and `layout::STACK_START_FX`,
  `layout::STACK_TOP`, `layout::PANEL_GAP` (only `layout.rs`; `DEFAULT_PANEL_SIZE`
  stays `pub`, used by `app.rs`).

## Deleted tests

none — no test was deleted or weakened. Every test-only item found is used by integration
tests under `crates/companion-overlay/tests/` (outside the owned paths), so none qualified
for "DEAD WITH OWN TESTS" or a `#[cfg(test)]` move; they are listed under
"Needs test-support feature" instead.

## Skipped

- **C-52 remainder (`panels::paint` / `PanelModel` in `panels/mod.rs`)** — kept: the only
  remaining caller is `crates/companion-overlay/tests/snapshot.rs:21` (the Lavapipe smoke
  snapshot), which is outside the owned paths. The fallback arm that made the placeholder
  unreachable in production is removed (see Done); deleting the placeholder itself needs
  that test changed or repointed — see Needs another area.
- **C-23 `text_at` / `place` merge** — skipped: the helpers differ in an edge case.
  `jungle_route::text_at` returns without an interact when the name is empty ("empty name
  ⇒ no node"), `jungler::text_at` always interacts (even for an empty label);
  `timers::place` paints with `Color32::PLACEHOLDER` instead of `WHITE` and uses a
  three-part salt `("timers_text", kind, index)`. Merging would change widget/accessibility
  behaviour for empty labels.
- **C-23 `gradient` merge (DU-17)** — skipped: `jungler::gradient` is a two-colour vertical
  4-vertex mesh; `loadscreen::gradient` builds an alpha grid over arbitrary column/row
  stops. Different inputs and vertices, not identical bodies.
- **C-23 bold fallback in `augment_badges.rs` (`Faces::of`)** — skipped: its fallback is
  `css_mono(ctx)` (the regular family, possibly the installed `CssMono`), not
  `FontFamily::Monospace`; `mono_bold` would change the painted font when the bold face is
  absent but `CssMono` is installed.
- **C-23 bold fallback in `loadscreen.rs`** — skipped: it only sets the bold family on a
  `RichText` when `weight_600 && bold_family`; the non-bold path keeps the `RichText`
  default family, which is not `Monospace`, so `mono_bold` is not equivalent there.
- **DUP-cross-crate-muse-p5:F4 (`ease_out` vs loadscreen `ease`)** — skipped: the curves
  differ — `cubic-bezier(0, 0, 0.58, 1)` with 60 bisection steps (`jungle_route.rs`) vs
  `cubic-bezier(0.2, 0.7, 0.2, 1)` with 24 steps (`loadscreen.rs`). Different painted easing.
- **DUP-cross-crate-muse-p5:F5 (`origin_of` ×2)** — skipped: `minimap::origin_of` rounds
  to whole physical pixels and returns `minimap_layer::Origin`; `augment_badges::origin_of`
  does not round, validates via `augments::Origin::new` (finite, scale > 0) and returns the
  distinct `augments::Origin` type. Merging changes pixel placement.
- **DC-ov-a-muse:F7 / DC-ov-b-muse:F4 (remaining visibility list)** — skipped beyond the
  four verified constants: the lead itself marks the list "not individually verified;
  compiler run needed", and the locations are truncated/shifted. Narrowing the rest blind
  (without a compile) risks breaking the integration tests that use these items as the
  crate's test API.
- **DC-ov-b-muse:F6 (`window.rs` test clone pair)** — skipped: the two `apply_plan` tests
  assert different plans (`topmost: true` re-assert vs does-nothing); lead verdict says
  "no redundancy", and merging test code is E3 territory outside this ticket's allowance.
- **FE-ov-panels-muse:F6 (`PanelCtx.scale` never read)** — skipped: confirmed set-but-never-read
  in `src` (`rg 'ctx\.scale'` = 0), but the integration tests construct `PanelCtx` with it
  ~18 times; removing the field means editing tests outside the owned paths (E3).
- **FE-ov-panels-terra:F4 / DUP-cross-crate-muse-p5:F3 / ARCH-overlay-native-muse:F6**
  (test-only observation/injection API: `panel_boxes`, `painted`, `with_reduced_motion`,
  `with_page_clock`, `with_wall_clock`, `jungler_record`, event getters) — skipped:
  production callers = 0 but integration tests use them heavily (e.g. `with_page_clock` in
  `tests/callouts.rs`, `tests/evidence_clock.rs`), so `#[cfg(test)]` would break them;
  a test-support feature is the lead's own classification. See Needs test-support feature.
- **C-06 items outside owned paths** — the other six C-06 locations
  (`companion-core` `build.rs:74`, `item_status.rs:418`, `live_board/dashboard.rs:606`,
  `overlay/next_buy.rs:316`, `overlay_control.rs:190`; `companion-app` `static_data.rs:694`)
  are not in this ticket's owned paths and were not touched.

## Needs another area

- **C-52 remainder** — `crates/companion-overlay/tests/snapshot.rs:7,21` imports
  `panels::{PanelModel, paint}` and calls `panels::paint(ui, Panel::Items, &PanelModel, &ctx)`.
  To delete the placeholder from `panels/mod.rs`, repoint this smoke snapshot at a real
  panel (or accept the test change) and then delete `PanelModel` + `panels::paint` there.
  Owner of `tests/` decides; `demo_panel`/`tests/smoke.rs` stay untouched either way.
- **C-37 follow-up** — `crates/companion-overlay/Cargo.toml` (outside `src/**`): the
  `futures-core = "0.3"` dependency and its comment (lines ~31–33, "Backend::subscribe
  returns impl Stream…") are now unused by the overlay crate (`rg futures_core
  crates/companion-overlay/src` = 0 after this change). Remove the dep + comment if no
  other target needs it; `companion-ipc` keeps its own `futures-core` dependency.
- **FE-ov-panels-muse:F6** — if `PanelCtx.scale` is to go, every `PanelCtx { … scale: … }`
  literal in `crates/companion-overlay/tests/` (and the field in `panels/mod.rs`) must
  change together.

## Needs test-support feature

All of these have zero production callers but are used by integration tests in
`crates/companion-overlay/tests/` (outside owned paths), so `#[cfg(test)]` would break
them; they need a test-support feature (or moving the tests) before they can leave the
production `pub` surface:

- **FE-ov-panels-terra:F4 / DUP-F3 / ARCH-F6** — `OverlayApp::panel_boxes`,
  `OverlayApp::painted`, `OverlayApp::with_reduced_motion` (the `with_*` builder seams in
  `app.rs` that only tests call; `with_catalog`/`with_inline_loadscreen` are used by the
  preview runner in `src/preview.rs` and are not part of this item),
  `OverlayState::with_page_clock`, `OverlayState::with_wall_clock`,
  `OverlayState::jungler_record`, store event getters. Used across `tests/callouts.rs`,
  `tests/evidence_clock.rs`, `tests/move_mode_shell.rs`, `tests/scenarios.rs`, etc.
- **DC-ov-a-kimi-p1:F1 / DC-ov-a-terra:F4** — `ItemCatalog::finish_load`
  (`tests/catalog.rs:711,722,1469`), `LoadTicket::waits_for_the_manifest`
  (`tests/catalog.rs:785,829,917,1697`), `ItemCatalog::note_asset_versions`
  (`tests/catalog.rs:569,571`, `tests/panel_jungler.rs:1142`, `tests/panel_wards.rs:1331ff`).
  Production goes through `claim().install_reported` / `fail_reported` instead.
- **DC-ov-a-kimi-p1:F2 / DC-ov-a-terra:F1 / Q-overlay-terra:F1** — `load_item_db` + `Loaded`
  (15 test refs: `tests/catalog.rs` many, `tests/panel_wards.rs:944` area). The lead notes
  this needs a shared `tests/common` helper, which is outside owned paths.
- **DC-ov-b-terra:F4 / DUP-overlay-ipc-terra:F5 / DC-ov-b-muse:F3** —
  `PanelGate::timers_visible` (`tests/gate.rs:601,609,614` only).
- **ARCH-overlay-native-terra:F4 / DC-ov-b-terra:F5 / DC-ov-b-muse:F2** — `demo_panel`
  (`crates/companion-overlay/src/lib.rs:56`), sole user `tests/smoke.rs`. C-52 explicitly
  forbids touching it in this ticket.
- **DC-ov-a-kimi-p2:F1 / FE-ov-panels-muse:F7** — `next_buy::paint`
  (`tests/panel_next_buy.rs:701`), `jungler::plate_size` (`tests/panel_jungler.rs:834`),
  `jungler::paint` (`tests/panel_jungler.rs:975` via `card_panel` alias),
  `loadscreen::env` (`tests/panel_loadscreen.rs:91,168,187,380`). Production uses the
  `*_with` variants. (Only `next_buy::plate_size`, with no caller at all, was deleted.)
- **DC-ov-b-terra:F3 / DUP-F12** — `PreviewRuntime::scenario_names`
  (`tests/scenarios.rs:298`), `PreviewRuntime::answer_jungle_route`
  (`tests/scenarios.rs:410`).
- **DC-ov-a-kimi-p2:F3 (half)** — `Received::received_at()` (`tests/hydration.rs:534,543`);
  production reads the field directly. (`Parsed::typed()` had no caller anywhere and was
  deleted outright.)
- **DC-ov-a-muse:F5 (half)** — `theme::install_fonts` (no production caller; used by
  `tests/evidence_clock.rs:215`, `tests/fonts.rs:380`, `tests/panel_loadscreen.rs:78`).
  `install_fonts_with` was narrowed to `pub(crate)` instead (internal caller only).

## Checks for the orchestrator

- `cargo clippy -p companion-overlay --all-targets` (and the Windows-gnu gate
  `scripts/gates.sh win`): most likely to catch a missed import, the `pub(crate)`
  `install_fonts_with`, the narrowed constants, or the `skills::format` signature change.
- `cargo test -p companion-overlay --test snapshot --test smoke` — placeholder panel and
  `demo_panel` paths (C-52); snapshots must be unchanged.
- `cargo test -p companion-overlay` (full panel/scenario suites, 107 snapshots): proves the
  `lay_out` / `mono_bold` / `Colors::css` / `child_at` merges paint byte-identically —
  snapshots must **not** need regeneration.
- `cargo test -p companion-overlay --test integration --test hydration` — `PipeBackend`
  session path after the `Backend` impl removal (C-37), plus `cargo test -p companion-ipc`
  to confirm the seam trait itself is unaffected.
- `cargo test -p companion-overlay --test catalog --test gate --test layout --test theme
  --test fonts` — `fail_load`/`Claim::fail` removal, `timers_visible`/`EVIDENCE_TTL`/
  stack-constant narrowing, `mono_bold`/`installed_or` font fallbacks.
- `cargo fmt --all -- --check` at the root workspace: import wrapping in
  `skills.rs`/`next_buy.rs`/`timers.rs` and the `heatmap::text` delegation were hand-formatted.
- Native smoke (`overlay --selftest` / CI `native-smoke`) for the `backend_pipe` and
  placeholder-fallback changes in the real binary.
