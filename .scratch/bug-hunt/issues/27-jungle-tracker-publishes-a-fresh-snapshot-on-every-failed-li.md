# 27 — Jungle tracker publishes a fresh snapshot on every failed live poll, forever
Status: resolved
Severity: low-medium
Kind: perf / resource
Confidence: confirmed (traced)
Slice: BackendCore
Type: task

- Location: `crates/companion-backend/src/live_client.rs:311` (error branch), `:136-139` (non-positive clock, 250 ms loop); `jungle_tracker.rs:435-451`, `:186-197`
- What: the transport-error branch calls `app.jungle_on_game_end()` every time it fails. `on_game_end` always runs `inner.clear(...)`, which increments generation and revision, and then always calls `publish_sync`. There is no "already cleared" check; `reset_relic_tracker` has one (`relic_reset_settled`). The app accepts each event because the revision is new and writes `state.jungle.set(Some(value))` (`companion-app/src/settings/overlay/events.rs:107-124`).
- Trigger: the app idles with no game running. Port 2999 is closed, so the poll fails every 1–5 s, and each failure serializes an event, pushes it to every lossless queue and writes a Dioxus signal. While the clock is ≤ 0 during load-in this happens at 4 Hz. `emit_status` was given dedupe for exactly this reason, so the UI is not woken every tick.
- Fix sketch: in `on_game_end`, return early without publishing when `live.is_none()` and the status is already `waiting_game`/`disabled`.

## Comments

- 2026-12-03 — fixed: on_game_end returns early when nothing would change. Test only_a_game_end_that_clears_something_is_published.
