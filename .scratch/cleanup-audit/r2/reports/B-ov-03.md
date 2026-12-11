# B-ov-03 report

Owned files edited: `crates/companion-overlay/src/panels/jungle_route.rs`,
`jungler.rs`, `loadscreen.rs`, `minimap_layer.rs`, `minimap_tool.rs`, `mod.rs`,
`next_buy.rs`. No other file was edited. Line counts below are approximate
(net, from the edits made).

## Done

- `panels/jungle_route.rs` — `MIN_WIDTH`/`MAX_WIDTH`/`PADDING`: `pub const` →
  private `const`. Proof: repo-wide `rg "jungle_route::(MIN_WIDTH|MAX_WIDTH|PADDING)"`
  over `crates tests tools scripts` returns no hits outside the file; only
  in-file uses remain. (Findings 21–28.)
- `panels/jungle_route.rs` — `plan()`: `css_mono(ctx)`/`css_mono_bold(ctx)`
  resolved once per plan and cloned into the `regular`/`bold` closures
  (was resolved per `lay_out` call). Same families, same input context.
  (Finding 19.)
- `panels/jungle_route.rs` — `capsule()`: the two identical half-circle loops
  merged into one loop over `[(to, true), (from, false)]`; the offset
  expression `(side*cos + direction*sin) * radius` is unchanged and still
  added for `to`, subtracted for `from`. (Finding 17.)
- `panels/jungle_route.rs` + `panels/jungler.rs` + `panels/mod.rs` —
  new `pub(crate) fn paint_labelled_text` in `mod.rs`; both local `text_at`
  helpers now delegate to it. Behaviour preserved: `jungle_route` passes
  `None` for an empty name (no interact node, as before), `jungler` passes
  `Some(label)` always (as before); scope salts `("jungle_route", id)` /
  `("jungler", id)` unchanged; both painted `Color32::WHITE` before.
  (Finding 14; also covers the `text_at` part of 44/46/48.)
- `panels/jungler.rs` — `MIN_WIDTH: pub const` → `pub(crate) const` (used by
  `src/app.rs:1609`, same crate); `MAX_WIDTH`/`PADDING`: `pub const` →
  private. Proof: `rg "jungler::(MAX_WIDTH|PADDING)"` has no hits outside the
  file; no test imports them. (Findings 70, 71.)
- `panels/jungler.rs` — `HeadPlan` gained `wanted_width`, computed in `head()`
  as `icon_width + name.galley.size().x + chip_width` (the exact sum `card()`
  recomputed from `ICON_SIZE`/`HEAD_GAP`/chip size); `card()` now reads
  `head.wanted_width`. Identical arithmetic, identical addition order.
  (Finding 59.)
- `panels/jungler.rs` — `head()` resolves `mono_bold(ctx)` once and reuses it
  for chip and name (was twice per head layout). (Finding 62.)
- `panels/jungler.rs` — `glow_image()`: separable Gaussian — `gx` precomputed
  per column, `gy` per row; per pixel still `strength * gx[column] * gy[row]`
  with the same `phi()` inputs, so every pixel value is bit-identical.
  (Finding 60.)
- `panels/loadscreen.rs` — module header corrected: the colour test pins the
  constants against the golden computed inks (`common::loadscreen_ink` reads
  the golden), it does not "read the HTML". Comment only. (Finding 74.)
- `panels/loadscreen.rs` — `paint_with`: `pub fn` → private `fn`. Proof:
  no references outside the file (`rg "loadscreen::paint_with"` = 0 hits in
  src/tests); internal callers are `paint()` and `LoadscreenWindow::show`.
  (Findings 71, 89.)
- `panels/loadscreen.rs` — `has_bold(ctx)` computed once per frame in
  `paint_with` and passed to `paint_track` (was once per track; the answer
  cannot change inside a frame). (Finding 84.)
- `panels/loadscreen.rs` — `paint_run()`: the `+` and `.` glyphs are laid out
  once and their galleys cloned per occurrence (was one
  `layout_no_wrap` per glyph per track per frame). Same font/colour/text, so
  the cloned galleys are identical to the per-glyph layouts. (Finding 83.)
- `panels/minimap_layer.rs` — `MARKER_LINE`/`MARKER_PAD_X`/`MARKER_PAD_Y`:
  `pub const` → private; `marker_rect`: `pub fn` → private with a new
  galley-based signature used only by `paint_marker`. Proof: no external
  references (`rg` over src/tests); `MARKER_FONT`/`MARKER_BORDER` stay `pub`
  because `tests/panel_minimap_layer.rs:16` imports them. (Findings 106, 112.)
- `panels/minimap_layer.rs` — one `text_galley()` helper replaces the three
  near-identical `marker_galley`/`inhibitor_galley`/`heal_galley` bodies
  (same `layout_no_wrap(text, font, color)` per call site, fonts unchanged).
  Each `paint_*` now layouts its label once with its final colour and derives
  the box from that galley (via private `marker_box` logic in `marker_rect`,
  `inhibitor_box`, `heal_box`) instead of layouting again in WHITE for the
  box and once more in colour for painting; layout metrics do not depend on
  text colour. The public `inhibitor_rect`/`heal_rect` keep their exact
  previous behaviour (WHITE layout) for their test callers. (Findings 92, 105.)
- `panels/minimap_layer.rs` — new `pub(crate) fn centered_box(center,
  text_width, line_height, pad_x, pad_y, border)`; `marker_rect` and
  `heal_box` use it, and `minimap_tool::target_rect` uses it with its own
  parameters (pad 4/2, border 1.0). Formula identical per caller:
  `Vec2(text + 2*(pad_x+border), line + 2*(pad_y+border))` centred.
  (Findings 94, 97, 100, 102.)
- `panels/minimap_layer.rs` — new `shadow_text()` helper; `paint_inhibitor`
  and `paint_heal` both call it with their own offsets slice and shadow
  colour, then paint the text exactly as before. (Findings 95, 96, 99, 101, 103.)
- `panels/minimap_tool.rs` — `TOOL_BORDER`, `HEADING_FONT`, `GAP`,
  `ACTIONS_TOP`, `LABEL_TOP`, `FRAME_BORDER`, `TARGET_FONT`, `TARGET_LINE`,
  `TARGET_PAD_X`, `TARGET_PAD_Y`: `pub const` → private. Proof: no external
  references; `TOOL_LEFT/TOP/WIDTH/PADDING/FONT` and `HANDLE_SIZE` stay `pub`
  because `tests/minimap_tool.rs:1428-1439` asserts them. `frame_rect` and
  `handle_rect`: `pub fn` → private (only in-file callers in
  `paint_frame`/`frame_box`). (Findings 111, 112, 114/115 in part.)
- `panels/mod.rs` — header rewritten: the "Tickets 28-38" reference removed;
  the current contract (shell decides, then calls the panel module) stated.
  Comment only. (Finding 133.) `paint_labelled_text` added here (see above).
  Net +20 lines.
- `panels/next_buy.rs` — `plan()` measures the gold digit height
  (`text_width(ui, "0", size).1`) once per row size (component/regular) and
  passes both heights to `measure()`; `measure()` no longer layouts `"0"`
  per row. Same measured values. (Finding 149.)
- `panels/next_buy.rs` — doc line on `plate_size_with` corrected to name
  `paint_with` (the function that honours `min_content_width`). Comment only.

Net size: additions ≈ 120 lines (helpers, comments, `wanted_width`,
separable-glow precompute), deletions ≈ 85 lines (duplicated loops, per-row
digit layouts, per-glyph layouts, `pub` qualifiers). No item was deleted
outright except the in-file helper bodies absorbed into `text_galley` /
`shadow_text` / `paint_labelled_text` / `centered_box`.

## Deleted tests

none — no test was deleted, skipped, ignored or weakened. `next_buy::plate_size`
was already absent from the current code (verified by `rg`), so nothing had
to be removed for it.

## Cross

- Double plan per frame (findings 1, 18, 20 / 61, 63 / 148): in
  `crates/companion-overlay/src/app.rs`, `Models::size_of` calls
  `route_panel::plate_size` / `jungler_panel::plate_size_with` /
  `next_buy::plate_size_with`, and the following `paint_*_at` call builds the
  same plan again via `paint`/`paint_with`. Fix in `app.rs`: compute each
  plan once per frame (e.g. extend the `PanelModels`/size step to retain the
  built plan and pass it into `paint_jungle_route_at` / `paint_jungler_at` /
  `paint_next_buy_at`), or cache the last plan in egui ctx data keyed by the
  view. Do not cache inside the panels without a key: fonts/theme can change.
- Shared plate constants (findings 15, 16, 54, 55, 57, 58, 45, 142–146):
  `MIN_WIDTH=190`, `MAX_WIDTH=320`, `PADDING`/`PLATE_PADDING = Vec2(9,7)` are
  defined in `jungle_route.rs`, `jungler.rs`, `next_buy.rs`, `skills.rs`
  (and plate geometry repeats in `wards.rs`/`timers.rs`). Central fix: add
  `pub(crate) const PLATE_PADDING / PLATE_MIN_WIDTH / PLATE_MAX_WIDTH` to
  `panels/mod.rs`, replace the definitions in all five/six modules, and update
  the test pins `next_buy::PLATE_PADDING` (`tests/panel_next_buy.rs:1008`)
  and the skills equivalent. `skills.rs`/`wards.rs`/`timers.rs` and the tests
  are outside this ticket's paths. Note the just-landed visibility narrowing
  (jungle_route consts private, jungler `MIN_WIDTH` `pub(crate)`) must be
  reconciled with any shared-const move.
- Test-only jungler wrappers (findings 29, 30, 47, 64–69): `jungler::plate_size`,
  `jungler::paint`, `jungler::boxes` have no product caller (product uses
  `plate_size_with`/`paint_with` in `app.rs`). Only callers are
  `tests/panel_jungler.rs:833` (`boxes`), `:834` (`plate_size`), `:975`
  (`paint`), plus `Pulse` field construction at `:997-1005`. Fix: repoint the
  test to `plate_size_with(..., MIN_WIDTH)` / `paint_with(..., MIN_WIDTH)`
  (and inline `place(&plan(...))` via a `#[cfg(test)]` helper or a
  test-support feature), then delete the three wrappers. Alternative per
  ticket rule 3: give `companion-overlay` a `test-support` feature like core
  and gate the wrappers behind it. `glow_image` is not test-only (called by
  `glow_texture`) and stays.
- Test-only loadscreen seams (findings 72, 73, 82, 85–88):
  `loadscreen::env` is a pure pass-through to `OverlayState::loadscreen_env`
  used only by `tests/panel_loadscreen.rs:73,150,169,362` — repoint those to
  `state.loadscreen_env(w, h)` and delete `env`.
  `LoadscreenWindow::reduced_motion`/`with_motion_source` is never set in
  product code (`new()` leaves it `None`; `show()` then reads
  `state.system_reduced_motion()`), only by `tests/panel_loadscreen.rs`
  (9 call sites, e.g. `:396,523,552`). Fix: delete the field and method,
  always read `state.system_reduced_motion()` in `show()`, and give the tests
  a way to set that on `OverlayState` (or a test-only setter in test-support).
- Dead placeholder `panels::paint`/`PanelModel` (findings 118–124, 129, 132):
  sole caller is `tests/snapshot.rs:21` (`an_empty_panel_renders_on_lavapipe`,
  snapshot `empty_panel`). Fix: delete the snapshot test (or repoint it at a
  real panel, e.g. `next_buy::paint_with` on an empty model), then delete
  `PanelModel` and `panels::paint` from `mod.rs` and the now-unused `Panel`
  import there. The shell's dispatch in `app.rs` (`Models::paint`) never calls it.
- `PanelCtx::scale` (findings 125–128, 130, 131): the field is written at
  every construction and read nowhere (`rg "ctx\\.scale"` = 0 in the crate;
  `PanelCtx` derives only `Clone/Copy/Debug`). Fix: remove the field from
  `mod.rs` and the `scale:` initialiser at `app.rs:633,1401,1455`,
  `panels/loadscreen.rs:252` (already the only owned construction; remove
  there too) and in the ~15 test constructions under
  `crates/companion-overlay/tests/`. Those files are outside this ticket.
- Stringly-typed core→overlay values (findings 90, 107): `InhibitorSpan.transform`
  (`"translateX(-50%)"` vs `"translate(-50%, -50%)"`, companion-core
  `overlay/inhibitors.rs:250,281,292`) is compared as a string in
  `minimap_layer.rs`, and `MarkerBadge.source == "manual"` is compared in both
  core (`overlay/minimap_layer.rs:598,792`) and the overlay. Fix in core:
  introduce `AnchorMode`/`MarkerSource` enums (with the same serialized/golden
  spellings if any), update the two overlay comparisons. Core is outside owned paths.
- `timers::place` (finding 13): `panels/timers.rs:264ff` paints with
  `Color32::PLACEHOLDER` and a `("timers_text", kind, index)` salt. It can
  adopt the new `panels::paint_labelled_text` if that helper gains a colour
  parameter; `timers.rs` is outside owned paths.
- `next_buy::font` / `wards::mono` (finding 141): both are
  `FontId::new(size, FontFamily::Monospace)`. Add `pub(crate) fn mono(size)`
  to `panels/mod.rs` and replace both; `wards.rs` is outside owned paths.
  (`child_at` in `mod.rs` is already the shared helper for next_buy/wards.)
- Heatmap visibility part of finding 28: `heatmap::CANVAS_OPACITY`, `compose`,
  `HeatTexture` are imported by `tests/heatmap.rs:19,73`, so their `pub` is
  required unless the overlay gains a test-support feature; nothing narrowed there.
- Test-pinned `pub` items kept deliberately (findings 106–116, 156):
  `minimap_layer::MARKER_FONT/MARKER_BORDER`, `inhibitor_rect`/`heal_rect`
  (`tests/panel_minimap_layer.rs:16,877,885`), `minimap_tool::TOOL_LEFT/TOP/
  WIDTH/PADDING/FONT`, `HANDLE_SIZE` (`tests/minimap_tool.rs:1428-1439`),
  `next_buy::PLATE_PADDING/MIN_CONTENT_WIDTH/Colors` (`tests/panel_next_buy.rs:
  975,1008,1010`), `loadscreen::INK…HOT` (`tests/panel_loadscreen.rs:23,908-915`),
  `jungler::Pulse` fields and `glow_image`/`boxes`. Narrowing any of these
  needs the overlay `test-support` feature (rule 3, TEST-ONLY).

## Bugs

- Finding 151 (`next_buy::font`): verified by reading. The legacy stylesheet
  (`tests/fixtures/legacy-overlay.css:144`) gives `.orow .gold`
  `font-family: var(--font-mono)`, which the theme maps to `css_mono()`
  (CssMono/Consolas stack, `theme.rs:533`). `next_buy.rs` measures and paints
  every row text — including the gold cell — with plain
  `FontFamily::Monospace` (egui's bundled mono). Trigger: fonts installed
  (`install_fonts` ran) and a next-buy row with a gold amount. Effect: the
  gold digits render in the wrong family (and measure with its widths)
  instead of the `--font-mono` face the page uses. This is a behaviour
  change, so per rule 4 it was not implemented here; the fix belongs in
  `next_buy.rs` `font()`/`text_width` (use `css_mono(ctx)` at least for the
  gold cell) together with the panel snapshot updates.

No other finding was verified as faulty behaviour: the double-plan and
double-layout findings (1, 18, 20, 61, 63, 105, 148) waste work but produce
the same output (layouts are deterministic for the same ui/view/theme);
the string comparisons (90, 107) work for the two transform values and the
`manual` source the core actually emits.

## Checks for the orchestrator

- `scripts/gates.sh rust` (fmt --check, clippy `-D warnings`, tests of both
  workspaces) — in particular `companion-overlay` tests:
  `panel_jungler`, `panel_jungle_route`, `panel_loadscreen`,
  `panel_minimap_layer`, `minimap_tool`, `panel_next_buy`, `heatmap`, `snapshot`.
- Watch specifically for: unused-import warnings after the `pub`→private
  narrowings (jungle_route/jungler/minimap consts), the new
  `paint_labelled_text` signature (`Option` label, `Id` by value) in both
  jungle panels, `HeadPlan.wanted_width` field order in the struct literal,
  `centered_box` visibility from `minimap_tool` (`super::minimap_layer::…`),
  and `measure()`'s new `gold_heights` parameter (single caller in `plan()`).
- Snapshot/golden suites must stay green unchanged: all edits are
  behaviour-preserving (identical galley layouts, identical arithmetic and
  colours); `glow_image` pixels are bit-identical by construction (same
  `phi()` inputs/products, hoisted per column/row).
- `npm run verify` is not required by these Rust-only overlay changes per
  CLAUDE.md, but the overlay Playwright/snapshot families above should be run
  via the rust gate's overlay tests.
