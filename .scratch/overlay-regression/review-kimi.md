# Independent review: 8fe4504..5d12682

What this change does: the range repairs the native overlay after the Rust rewrite, adds executable metadata and Win32 layered-window behavior, extends overlay self-tests, and adds scoreboard item differences plus jungle-tracker timing. The review assumes one desktop user, one app process and one overlay child, with continuous in-game rendering.

Review status: in progress. Read-only review; no builds, tests, formatters or app launch were run. `.scratch/**` changes and PNG snapshots are excluded.

## Must fix

1. **major — A recreated viewport can inherit the old HWND's layered-window cache entry** (`crates/companion-overlay/src/window.rs:179-186,228-260`)
   - **Runtime:** Windows may reuse an HWND when a viewport is destroyed and recreated. `applied.retain(IsWindow(...))` then keeps the old window's `Applied` entry because the numeric handle is valid again. If the new window has the same rectangle, visibility and extended style as the cached command, `apply_plan` skips `SetLayeredWindowAttributes`; the new layered window has no alpha attributes and DWM can again show only a stale frame. [INFERENCE: depends on Win32 reusing the handle and the new initial style matching.]
   - **Evidence:** The cache key is only `hwnd.0 as usize`; there is no viewport generation or creation identity. The comment at lines 183-184 says recreation must force a full apply, but `IsWindow` cannot distinguish the old window from a new window with the recycled handle. The layered attributes themselves are per-window state and are not covered by `GetWindowLongPtrW` readback. The Glow-to-WGPU fallback in `cli.rs:372-420` is a real same-process window-recreation path, and the pipe reader can cache a command while the first window exists. A visibility mismatch forces only `geometry_and_visibility`; it does not force the layered-attribute call when the recycled window's style already matches.
   - **Minimal fix:** Do not use `IsWindow` as a recreation guard. Reapply the layered attributes on every visible apply, or clear/key the cache by a real viewport generation. Add a unit case where the same numeric handle represents a new window with identical command and style.

## Should fix

2. **minor — A stale background callback can hide the overlay after League is foreground again** (`crates/companion-win/src/win_overlay.rs:420-455`, `crates/companion-app/src/desktop/host.rs:119-122`)
   - **Runtime:** Alt-tab out and back quickly. The background job is queued first, but the foreground job can acquire the shared turn first, show the overlay, and then the older background job hides it. It stays hidden until the next live poll (about one second). [INFERENCE: `spawn_blocking` does not provide a FIFO submission-order guarantee here.]
   - **Evidence:** Desktop jobs are independent `spawn_blocking` tasks. `MAIN_THREAD_TURN` serializes their execution but does not order their submission. The foreground closure rechecks `league_game_is_foreground()` at lines 379-380; the background closure has no equivalent current-foreground guard and calls `w.hide()` directly at line 450.
   - **Minimal fix:** At the start of the background closure, return when the current foreground owner is `Game` or `Overlay`. This discards an obsolete hide without changing the scheduler.

## Checked fine

- The child is bound to a kill-on-close job before the pipe handshake, quick crashes stop after five attempts, and quit hides the window, removes the tray and ends the child before the bounded cache flush. I found no child/job lock held across an `.await`.
- The scoreboard probe polls through capture warm-up, checks the held key and generation, requires two agreeing presses before persistence, publishes geometry clears, uses the live client origin, and rejects a HUD-scale mismatch in the overlay. The committed one-buffer capture drops held/stale frames before waiting for a fresh one.
- The tracker releases WGC at the minute limit, gates late emission and calibration, restarts when the limit is raised, and avoids the stalled-clock overwrite while over the limit. The new config is optional when absent, en/de/es/ko strings exist, and the preview control is covered.
- `scoreboard-geometry` is additive through the enum, replay, desktop forwarding, README and contract counts. `scoreboardGeometry_v1` and `activeUntilMinute` follow the existing versioned-key/config shapes; no existing persistence key was renamed.
- The changed game-facing paths remain read-only: window metadata/WGC pixels and `GetAsyncKeyState`; no memory read, injection or input synthesis was added. Tracker and probe state locks are released before event publication and are not held across `.await`.
- Prior reviews' confirmed warm-up, geometry invalidation/origin, confirmation, key-only polling, window readback and minute-limit fixes were checked against commit `5d12682`; their still-open findings are not repeated above.

Not checked: no build, test, formatter, game or overlay execution was performed, per the read-only assignment. Runtime claims that depend on Win32 handle reuse or task scheduling are marked `[INFERENCE]`.

Verdict: CHANGES_REQUIRED — fix finding 1; finding 2 should also get the small foreground guard.
