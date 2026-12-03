# 19 — The timeline shows a 5:00 dragon timer when soul point is already proven (real spawn is 6:00)
Status: resolved
Severity: medium
Kind: bug
Confidence: confirmed (traced)
Slice: CoreOverlayModels
Type: task

- Location: `crates/companion-core/src/overlay/timers.rs:256-267`
- What:
  - In non-strict mode, which the timeline uses (`timeline.rs` `rows_of` calls `timer_rows_data(&timer_live, false)`), any non-Elder `DragonKill` gets `duration = 300` with the label `"Drache"`.
  - The 360 s / "Elder" rule only runs in `strict_dragon_duration`, which the timeline never calls.
  - A missing event can only undercount kills. So when the visible events already show 4 drakes for one team, soul point is proven even if the history is incomplete.
- Trigger: a team takes its 4th drake. The in-game timeline counts down 5:00 ("DRACHE"), but Elder spawns at 6:00. The countdown hits zero 60 s early.
- Fix sketch: in non-strict mode, apply 360 / "Elder" whenever the visible `DragonKill` events show ≥4 kills by one team. Keep returning `None` only for the strict minimap. (This is JS parity: `minimap-timers.js:51` does the same.)

## Comments

- 2026-12-03 — fixed: Non-strict timeline shows 6:00 Elder once the visible events prove 4 drakes of one team. Goldens/snapshots regenerated.
