# 20 — The overlay rebuilds every model from raw JSON on every egui frame, at 60 Hz while the jungler is MIA
Status: resolved
Severity: medium
Kind: perf
Confidence: call path confirmed. That this matters next to a running game is likely.
Slice: CoreOverlayModels
Type: task

- Location:
  - Builds parsed on every call: `crates/companion-core/src/overlay/next_buy.rs:363`, `:412`. `NextBuyModel::build`, called once per frame at `companion-overlay/src/app.rs:1173`, re-parses the whole `builds_v2` store, plus `skips_v1`, the current champ, etc.
  - Calibrations rebuilt per call: `crates/companion-core/src/overlay/minimap_layer.rs:185` (`Calibrations::table` rebuilds the whole map), `:265` (`resolve`), `:293` (`legacy_reference`). The marker frame, inhibitor layer and heal layer each call `resolve`, so up to 3× per frame. The shell also re-parses the stored text each frame (`store.rs:960` `Calibrations::read`).
  - Live payload deserialized repeatedly: `minimap_layer.rs:312`, `:544-547`, `:756`. The live payload is turned into a `TimerLive` 2-3× per frame, which clones all events and players. `timers.rs:228` then clones the events again.
- What: these builders keep no state, so every repaint redoes JSON parsing and allocation. A danger-level jungler card animates forever (`jungler_page.rs:361-372`: `Level::Danger` means `animates_at` is always true). The shell then asks for `PULSE_FRAME = 16.667 ms` repaints (`overlay/src/app.rs:1437`), and each repaint also clones the whole `OverlayState` (`app.rs:1160`).
- Trigger: the enemy jungler is MIA for 45 s or more, which happens most of a game. The overlay then re-parses the builds store, the calibrations and the live events about 60 times per second while the game runs.
- Fix sketch: cache the parsed `builds_v2` / calibrations per pref revision. Resolve the geometry once per frame and pass it to all three layers. Deserialize `TimerLive` once per live payload, not once per frame. Let `timer_rows_data` borrow the events instead of cloning them.

## Comments

- 2026-12-03 — fixed: Overlay models/timeline memoized per store revision, calibrations once per frame, TimerLive once per payload.
