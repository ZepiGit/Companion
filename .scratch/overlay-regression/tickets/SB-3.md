# SB-3 — Fix the review findings on scoreboard item diff (SB-1/SB-2) and PF-1

Review: `.scratch/overlay-regression/review-scoreboard-perf.md` (read it fully). PF-2 (augment_capture.rs ring) has been
REVERTED by the orchestrator — `augment_capture.rs` is back to the committed blocking readback, so B1, B2 and M1 no longer
apply as written. Re-check B1 anyway: the probe must get a real frame from the committed `latest()` semantics (if the
first call after starting a capture can legitimately return no frame, retry within ~1 s like the jungle calibration loop).

## Fix (orchestrator decisions are binding)
- **M2 (stale geometry):** event payload gains the HUD scale and a nullable form; at game start / runtime replay the
  backend sends the cached geometry for the CURRENT client size × scale or an explicit "none" so the overlay drops an
  old placement. The overlay stores only the latest message and never draws a geometry whose client size differs from the
  live client size. Keep the event name `scoreboard-geometry`, additive fields, update README/contract if the shape changes.
- **M3 (moving window):** convert with the live League client origin the overlay already receives (find the most recent
  game-client rect the overlay knows, e.g. jungle/minimap geometry or the window message); fall back to the event's origin
  only if nothing newer exists.
- **M4 (unconfirmed persistent cache) — decision:** key the cache by client width × height × GlobalScale × game patch
  (major.minor from the live client `gameData`/version the backend already has; additive key, `scoreboardGeometry_v1`
  stays the storage key, old entries without patch are ignored). Persist only after two detections on two separate key
  presses produced the same geometry (±2 px); until then use the first detection for the current game only (in memory).
  A detection that disagrees with the in-memory one replaces it and restarts confirmation.
- **M5 (PF-1 healing):** in `crates/companion-overlay/src/window.rs`, base the "unchanged" decision also on the real window:
  `GetWindowRect` vs command rect and `IsWindowVisible` vs command visibility; any mismatch → full apply. Keep the topmost-only
  path when everything matches. Extend the pure plan tests.
- **M6:** stays an open live check (orchestrator), no code.
- **Minors:** fix the double Malgun font load; update the settings illustration/anchor text and README to describe the item
  diff inside the Tab scoreboard; add focused tests for the probe's decision logic (cache key, confirmation, size mismatch →
  no draw) and for the placement conversion at DPI ≠ 100 % with a negative monitor origin. Add one CHANGELOG line for PF-1
  in the existing unreleased entry (no PF-2 entry).

## Constraints
Repo `C:\Users\miche\Desktop\Companion - Kopie`, `CLAUDE.md` rules. Another agent edits the jungle tracker "active until"
feature (`jungle_tracker.rs`, `overlay/jungler.rs`, `overlay_cards/jungle.rs`, jungle settings UI, jungle keys in i18n) —
do not touch those. Git Bash: `cargo +stable-x86_64-pc-windows-gnu`. Run scoped checks until green:
`check -p companion-overlay --all-targets`, `test -p companion-overlay --lib`, `--test panel_item_diff`, `--test gate`,
`--test layout`, `--test move_mode`; `test -p companion-core --test scoreboard`; `test -p companion-backend --lib scoreboard`;
`test -p companion-ipc`. Do not regenerate snapshot PNGs (orchestrator). No app launch, no commits.

## Acceptance
Each of M2–M5 and the minors addressed with path:line; checks above green; final answer lists changed files and test output lines.
