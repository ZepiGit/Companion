# 59 — After a request times out, the overlay stays connected but every later command fails silently, and nothing restarts it
Status: resolved
Severity: low
Kind: concurrency
Confidence: likely (the code path is traced; the trigger needs the host to stop reading the pipe for more than 5 s)
Slice: OverlayIpcWin
Type: task

- Location: `crates/companion-ipc/src/protocol/session.rs:251-263`, `session.rs:335-343`, `session.rs:586-600`, `session.rs:433-555`
- What: when an `invoke`/`send_ordered` write times out or fails, it calls `finish(...)`. That only sets `closed_tx` and drains `pending`. The cancelled `write_all` may have left half a line on the wire (the comment says so).
  - The reader task never looks at `closed_rx`, so events and Window messages keep flowing and the overlay keeps drawing.
  - Every later `invoke`/`send_ordered` returns the stored error immediately (`closed_rx.borrow()` fast path): storage writes, icon fetches, jungler/relic snapshots, minimap publishes.
  - `send_ordered` never schedules a deadline for an id it could not send, so that hydration call waits forever.
  - The host's `next_line` keeps waiting for the newline of the partial request, so neither side ends the session, and the host's restart-on-exit never runs.
- Trigger: the host's serve loop stops reading for more than 5 s (stalled runtime or blocked write) while the overlay is writing a request.
- Fix sketch: in `finish`, end the session for real: wake the reader through a shutdown channel so it drops the read half and the stream ends, or shut down the write half. The event loop then sees EOF and the host restarts the child.

## Comments

- 2026-12-03 — fixed: A failed/timed-out request write ends the whole session.
