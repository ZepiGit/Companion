# SB-2 — Render the item value difference inside League's Tab scoreboard; remove the separate panel

## Inputs
- Design spec (authoritative for placement, sizes, colours, number format, visibility): `.scratch/overlay-regression/DESIGN-1-spec.md`,
  sections **0, A.1–A.8, B.3, B.4, C.6**. Sections B.1/B.2 (background setting) and C.1–C.5 (palette/theme migration)
  are NOT part of this ticket — use the colours section A names directly as local constants for now; a later ticket
  moves them into the theme.
- Geometry arrives on the new event `scoreboard-geometry` (already implemented, uncommitted, in the working tree):
  payload `{clientWidth, clientHeight, panel{x,y,width,height}, headerSeparatorY, seamX, rows[5]{y,height}, gameClientRectPx{x,y,width,height}}`
  — see `crates/companion-core/src/scoreboard.rs` (serde types) and `crates/companion-backend/src/scoreboard_probe.rs`.
  Coordinates are League-client pixels; `gameClientRectPx` places the client on screen (the overlay window covers the
  monitor; convert with the window origin the way the jungler/minimap layer converts `geometry.gameClientRectPx`).
- Item diff data: `companion_core::overlay::item_diff` (+ `view.rs`), today drawn by
  `crates/companion-overlay/src/panels/item_diff.rs` as a free 560 px panel.

## Repo rules
Repo `C:\Users\miche\Desktop\Companion - Kopie`, read `CLAUDE.md` first. English why-comments, no new dependencies,
`Result<_, String>`. Persistence keys stable. The overlay is click-through. Visibility = the item diff's hold key is
held (default Tab; `overlayHold_v1` entry `itemdiff`), master switch on, `itemdiff_v1` on, geometry known for the
current client size — nothing else (no "is the scoreboard open" check). Do NOT run cargo/npm/builds/tests/formatters
now (Michel is playing; a build would cause stutter and skew a running measurement) — edit only; the orchestrator
compiles and tests later. Do not touch jungle tracker files (another agent: `jungle_tracker.rs`,
`overlay/jungler.rs`, `overlay_cards/jungle.rs`, jungle settings UI) or the scoreboard probe/detector files.

## Change
1. Overlay store: accept `scoreboard-geometry` (store latest per client size; follow how `jungle-tracker` /
   other events are received in `crates/companion-overlay/src/store.rs` and `app.rs::receive_event`).
2. New renderer (e.g. `crates/companion-overlay/src/panels/item_diff_scoreboard.rs`) drawing exactly spec A.2 (per-player
   value), A.3 (per-pair difference at the seam with direction triangle, equal `=`, unknown `?`), A.4 (team totals tab
   under the bottom border), A.5 (number format, locale-dependent separator; `≥` for incomplete totals), legibility
   per B.3 (text outline) with B.4 fonts (only fonts the overlay already bundles or can load from the system the way
   `system_fonts.rs` does). Scale all sizes by `row_height / 101` per spec 0. Painted only while visible per A.7;
   nothing when geometry is missing (A.6). Click-through, never interactive, not movable in move mode (it is
   anchored to the scoreboard) — make sure move mode no longer shows an "Item difference" placeholder.
3. Remove the free item-diff panel: its painting, its movable-panel entry, its stored position handling and move-mode
   placeholder (`Panel::ItemDiff` or equivalent in `gate.rs` / `layout.rs` / `move_mode.rs` / `app.rs`), as a clean
   cutover. Keep the `itemdiff_v1` switch and the hold-key setting (they now control the scoreboard variant). Keep
   persistence keys of old positions readable (ignored), never renamed. Update the settings card text for item diff
   (de/en/es/ko) to say it appears inside the Tab scoreboard (find it in `companion-core/src/overlay_cards/` / i18n).
4. Tests: renderer unit tests on a synthetic geometry + item diff view (positions per spec C.6 at s = 1, scaling at a
   1920x1080 geometry, `?`/`=`/`≥` cases, nothing painted without geometry or without the key). Delete/replace tests and
   snapshot goldens that pin the old free panel (list them; do not regenerate goldens — the orchestrator does it).

## Acceptance
- Holding the key in game paints values in each row, pair differences at the seam and the totals tab under the
  scoreboard, aligned to the received geometry; nothing else of the old panel remains.
- Final answer: changed/deleted files (one line each), list of tests/goldens removed or expected to change, anything
  you could not verify without compiling.
