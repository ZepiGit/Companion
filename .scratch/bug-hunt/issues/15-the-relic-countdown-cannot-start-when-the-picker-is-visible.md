# 15 — The relic countdown cannot start when the picker is visible on the minimap, and a champion passing over the relic cancels a running one
Status: resolved
Severity: medium
Kind: bug (it matches the spec; the spec itself defeats the feature)
Confidence: likely. That `Unknown` clears the timer is confirmed and pinned by the test `relic_unknown_no_initial_spawn`. That the champion icon is drawn over the relic icon is an inference.
Slice: BackendVision
Type: task

- Location: `crates/companion-backend/src/relic_vision.rs:355-367` (any ring deviation over 12 returns `Unknown`); `crates/companion-backend/src/relic_tracker.rs:111-114` (`Unknown` resets the timer), `:128-137` (a countdown starts only when the state is `Present`)
- What: The ring under test is 1.25–1.75·r. With the measured profile r = 9.5 px, so the ring is about 12–17 px from the relic centre. A minimap champion icon is about 0.088·381 ≈ 33 px wide, so a champion standing on the relic covers both the disk and the ring. The ring average then differs from its reference by more than 12, `observe` returns `Unknown`, and `apply_observation` resets the timer to `RelicTimer::unknown`. When the icon leaves, the relic reads `Absent`, but the state is `Unknown`, not `Present`, so no countdown starts. The same thing cancels a countdown that is already running whenever any champion crosses the relic spot, which is common in ARAM lanes.
- Trigger: an ally, or any enemy visible on the minimap, picks up a heal relic. No timer is ever produced.
- Fix sketch: before the spec ships further, decide whether an occlusion `Unknown` should only pause the hysteresis, keeping the last confirmed `Present` and any running deadline, instead of clearing the timer. This is a spec change (T2.5 §108 and §149), not just a code change.

## Comments

- 2026-12-03 — fixed: Occlusion Unknown keeps the confirmed state and a running deadline. Pinned test updated, new relic_occlusion_keeps_confirmed_state_and_countdown.
