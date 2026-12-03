# 47 — WGC frame pool hands each tick a frame about one tick old
Status: resolved
Severity: low
Kind: perf
Confidence: likely. This relies on WGC behaviour I'm fairly but not fully sure of: a full pool stops accepting new frames until frames are taken out.
Slice: BackendVision
Type: task

- Location: `crates/companion-backend/src/augment_capture.rs:249-254` (pool of 2 buffers), `:284-288`; consumers stamp time after retrieval (`jungle_tracker.rs:1506`, and commit time in `augment_overlay::observe`)
- What: Frames are pulled only once per tick (every 250, 166 or 200 ms). The two buffers fill right after the previous drain, so the "newest" frame `latest()` returns was captured about one tick ago. Jungle sightings are stamped with `unix_ms()` at retrieval, and augment evidence is committed with a fresh `now_ms`, so the image looks newer than it is.
- Trigger: always, during capture.
- Fix sketch: drain and close the stale frames, then wait briefly for the next one, or use `frame.SystemRelativeTime()` as the evidence timestamp.

## Comments

- 2026-12-03 — fixed: Capture returns a frame drawn after the call; later reduced to a one-buffer pool (one copy per tick).
