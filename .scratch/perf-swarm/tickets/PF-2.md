# PF-2 — Jungle/augment capture: non-blocking GPU→CPU readback

## Why (evidence: `.scratch/perf-swarm/PerfCode.md` item 2)
The shared Windows.Graphics.Capture path in `crates/companion-backend/src/augment_capture.rs` copies the ROI
(`CopySubresourceRegion`, ~435-497) into ONE staging texture and immediately `Map(D3D11_MAP_READ, flags=0)`s it. That Map
blocks the capture thread until the GPU has finished all earlier queued work, i.e. it synchronises Companion's D3D11
device with the GPU ~6 times per second while League renders at 240 Hz. Framepool has POOL_BUFFERS=1. Measured CPU cost is
small (~1.5 % of a core for the jungle thread); this removes a GPU sync point, it is not a proven stutter cause.

## Change (file: `crates/companion-backend/src/augment_capture.rs` only, plus its own tests; touch nothing else)
- Use a small ring of staging textures (2-3, sized to the ROI, recreated on ROI/size change). Each tick: copy the newest
  frame's ROI into the next slot, then try to read the OLDEST pending slot with
  `Map(..., D3D11_MAP_FLAG_DO_NOT_WAIT)`; on `DXGI_ERROR_WAS_STILL_DRAWING` return "no new pixels this tick" (callers
  already handle a tick without a fresh ROI — verify how `jungle_tracker.rs` and the augment observer treat it; if the
  public API returns `Option`/an error for "no frame", reuse that). This adds at most one tick (~170 ms) of latency, which
  is fine for jungle/augment detection.
- Keep the public API of the module unchanged so `jungle_tracker.rs` (being edited by another agent — do NOT edit it) and
  `augment_overlay.rs` need no change. If that is impossible, stop and report what would have to change.
- Consider POOL_BUFFERS = 2 only if it is needed for the ring; justify in a comment.

## Constraints
Repo `C:\Users\miche\Desktop\Companion - Kopie`, read `CLAUDE.md` (read-only towards the game: this only reads the
window's pixels via WGC, unchanged). Do NOT run cargo/npm/builds/tests/formatters (Michel is playing League). Edit only;
no commits.

## Acceptance
- No blocking `Map` (flags 0) remains on the per-tick path; staging ring with DO_NOT_WAIT; ROI/size change recreates the
  ring; device-removed handling unchanged.
- Pure ring bookkeeping (which slot to write, which to read, when it is empty) extracted and unit-tested.
- Final answer: changed files, behaviour change for callers (latency), tests added, anything unverified without compiling.
