# 45 — A loaded jungle asset set can be silently discarded, which produces a false "Icon-Lader beendet" and a 15 s delay
Status: resolved
Severity: low
Kind: bug
Confidence: confirmed (traced); the trigger is rare
Slice: BackendVision
Type: task

- Location: `crates/companion-backend/src/jungle_tracker.rs:1438-1461`
- What: The match arm `Ok(Ok(mut ready)) if load.generation == live.epoch && current(&app, live.epoch)` receives the result even when the guard fails. The guard then falls through to `_ => {}`, which drops the `AssetSet` and leaves `pending` as `Some`. On the next tick `try_recv()` returns `Disconnected`, so the loop sets status `unavailable` ("Icon-Lader beendet") and `next_retry = now + 15 s`.
- Trigger: `current()` turns false between the check at the top of the loop and this arm, for example when the TTL boundary above is crossed or the master revision changes during the tick in which the assets arrive.
- Fix sketch: match `Ok(Ok(ready))` without a guard and check freshness inside the arm. If it fails, drop the result and set `pending = None` without the 15 s penalty.

## Comments

- 2026-12-03 — fixed: Asset result accepted without the guard; no false 15 s penalty.
