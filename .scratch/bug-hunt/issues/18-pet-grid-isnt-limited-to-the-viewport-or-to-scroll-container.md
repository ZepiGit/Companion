# 18 — Pet grid isn't limited to the viewport or to scroll containers, so the pet's target can be off-screen
Status: resolved
Severity: medium
Kind: bug + perf
Confidence: confirmed (traced). The off-screen walk itself is likely; I did not see it run.
Slice: CoreOverlayModels
Type: task

- Location: `crates/companion-app/src/pet.rs:43-67` (`measure_into`), `crates/companion-app/src/pet.rs:437-484` (`MEASURE_SCRIPT`), `crates/companion-core/src/pet.rs:31-33` (`Grid::build`), `crates/companion-core/src/pet.rs:283` (`largest_region`)
- What:
  - `measure_into` takes the grid width and height from the content rects: `content.iter().map(|r| r.y + r.h).fold(120.0, f64::max)`, and the same for width.
  - `MEASURE_SCRIPT` pushes every `getBoundingClientRect()` / `getClientRects()` it finds. It does not clip them to the scroll container.
  - The deleted `ui/pet.js` (git `1474460^`, lines 183-209) used the viewport `W = layer.clientWidth, H = layer.clientHeight` and clipped every rect with `inter(r, clip)` against its overflow ancestor. It also re-measured on `main` scroll (`pet.js:895`). The port does neither.
  - `main { overflow-y: auto }` (`style.css:433`), so content below the fold is measured at y > viewport height.
  - `largest_region` returns `(min_index, max_index)`. The walk target is therefore the bottom-most row of the pocket, which on a long page is below the fold. The layer is `position: fixed; inset: 0; overflow: hidden`, so the sprite walks out of view.
- Trigger:
  - A long scrolled page (e.g. 20 000 px of content) gives a grid of about 400×5000 = 2M cells.
  - Each pass then allocates roughly 60 MB across the grid, `sat`, the A* arrays (`score`, `estimate`, `prev`, `closed`) and `largest_region`.
  - A* likely hits its 120 000-step cap on a 5000-row route, so `walk_for` falls back to `vec![from]` and the pet stands still.
  - Scrolling never re-measures, so the obstacles go stale.
- Fix sketch: pass the layer's `clientWidth`/`clientHeight` as width/height, and in `MEASURE_SCRIPT` clip rects to their overflow ancestor and to the viewport (the old `inter` logic). Re-measure on `main` scroll.

## Comments

- 2026-12-03 — fixed: Pet grid = layer client box, rects clipped to window/overflow ancestors, re-measure on scroll.
