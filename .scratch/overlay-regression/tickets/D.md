# Context
Repo `C:\Users\miche\Desktop\Companion - Kopie` (LoL Companion, Rust, Windows 11, Git Bash). Read `CLAUDE.md` at the repo root first. Boundary: the jungle tracker only looks at pixels of the game window through Windows.Graphics.Capture (screen capture), read-only; nothing in this ticket may add any other access to the game.

Bug (user report): in a real ranked game the jungle tracker caused noticeable lag. Diagnosis found no CPU hotspot in detection; the costly part is the capture lifecycle in `crates/companion-backend/src/jungle_tracker.rs` `observe_loop`: any error or any loss of League foreground drops the capture (~1654-1660) and the next tick (6 Hz, `:22`) builds a brand-new D3D11 device and WGC session (~1521) — with no backoff, up to six times a second; the log of that game shows nine foreground flips within a minute, i.e. nine full rebuilds. The sibling augment capture waits 15 s after a failed start (`augment_overlay.rs:32`). The observe loop also writes no log line at all, so nobody can see whether captures start, fail or restart.

Read completely before editing: `.scratch/overlay-regression/findings-jungle-lag.md` (causes 1 and 2 and their fix proposals, the "default and gating" section) and `.scratch/overlay-regression/findings-rewrite-regressions.md` (R5 and its fix proposal: `StartCapture` failed once with `E_INVALIDARG` 0x80070057 on this PC).

# Rules
- Edit ONLY the Target files. If another file must change, do not edit it; report it.
- Do NOT run cargo, npm, builds, tests, formatters or gates; do NOT launch anything (a League client is running); do NOT touch `CHANGELOG.md`/`README.md`; do NOT commit. The orchestrator compiles, formats and tests afterwards.
- You cannot compile: read each API at its definition; keep `#[cfg(windows)]` gating consistent (the crate builds and tests on Linux CI; pure helpers un-gated and unit-tested). No new dependencies.
- Do not invent values the game does not provide (D-04) and do not change detection results, cadence (6 Hz) or the minimap ROI.
- You may spawn agent `m4` as a read-only scout.

# Target
- `crates/companion-backend/src/jungle_tracker.rs`
- `crates/companion-backend/src/augment_capture.rs` (shared capture type; `augment_overlay.rs` also uses it — keep that consumer working)
- `crates/companion-backend/src/augment_overlay.rs` (only for the R5 diagnostic and to adapt to a changed `augment_capture` signature)

# Change
1. **Pure lifecycle helper** (un-gated, in `jungle_tracker.rs`), e.g. a small state machine `CaptureLifecycle` with `fn step(&mut self, now: Instant, wanted: bool, foreground: bool, last: Outcome) -> Action { Keep, Start, Drop, Idle }`:
   - League loses foreground: keep the session for a grace period of 10 s without reading frames (no `Map`/copy while not foreground); drop it only when the grace expires. Foreground returns within the grace → continue with the same session, no rebuild.
   - Tracker not wanted (pref off, mode rejected, not in game, overlay master off — the existing conditions ~1408-1438): drop immediately, exactly as today.
   - After a failed start or a failed frame read: drop, then wait 1 s, 2 s, 4 s, 8 s, 15 s (cap) before the next start; a successful frame resets the backoff.
   Wire `observe_loop` to it without changing what it publishes.
2. **Reuse the D3D11 device.** `augment_capture.rs` creates a device per capture (~237-272). Let the caller keep the device across restarts (e.g. a device handle owned by the observe thread and passed into `Capture::start`, or a cached device inside a small holder); recreate it only when the failure says the device is gone (`DXGI_ERROR_DEVICE_REMOVED`/`_RESET`). Keep the single-buffer pool and the one-copy-per-tick path from commit `3bfbd00`.
3. **Logging** (info, only on change — no per-tick lines): tracker status transitions (off / rejected with reason / waiting for foreground / capturing / backing off with the error and the delay), capture start (window client size, ROI) and stop (reason). Follow the wording style of the existing German log lines in `augment_overlay.rs` ("Augment-Aufnahme gestartet …") with a `Jungle-` prefix.
4. **R5 diagnostic.** When `Capture::start` fails, the warning must name the failing stage and the window/client size and DPI-relevant inputs it was called with (see the R5 proposal), for both consumers.
5. **Tests**: unit tests of the lifecycle helper — grace keeps the session across a 3 s foreground loss, drops after 10 s; backoff ladder and cap; reset after success; not-wanted drops at once; no `Start` is ever issued more often than the backoff allows across a simulated minute with nine foreground flips (assert the count of `Start` actions is 1).

# Acceptance
- Nine foreground flips inside a minute cause zero capture rebuilds; a persistent start failure causes at most one start attempt per backoff step, not six per second.
- No D3D11 device is created while one from an earlier capture is still valid.
- With the tracker off (`jungleTracker_v1`) nothing is captured and only the parked thread remains, as today.
- `augment_overlay.rs` behaviour is unchanged apart from the richer failure warning.
- Final answer: changed files with one line each; new/changed signatures; tests added; anything you are unsure compiles.