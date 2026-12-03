# 07 — `PetHost` re-renders every second and rebuilds its ~24 KB JS script, even with the pet switched off; its two page timers keep messaging Rust ~9 times a second
Status: resolved
Severity: medium
Kind: perf
Confidence: confirmed (traced)
Slice: AppShellState
Type: task

- Location: crates/companion-app/src/pet.rs:703, 905-956 (`clock.set(now)` at 945), 1121, 965-1050, 194-213
- What: in render, `let pet_shows = presence.read().shows() && ...` (703) subscribes `PetHost` to the whole `Presence` value. The presence clock runs `clock.set(now)` on every visible second (945), and `Presence::advance` changes `vis`/`elapsed` every second (companion-core/src/pet.rs:1352ff). So `PetHost` re-renders at 1 Hz.
  - Each render parses `petSettings_v1` and `petBond_v1` again, counts grid cells, and on desktop runs `let script = hook_script_native(meals, ...)` (1121). That `format!`s the ~24 KB machine script (pet.rs:1392-1884), but only the first `use_hook` ever uses it.
  - The clock hook never checks `pet_on`. `PetHost` is always mounted (app.rs); only `?pet=off` returns early. So this happens for the whole session even when the user turned the pet off.
  - The 120 ms walk timer (`page_timer(WALK_MS)`) and the 1 s timer keep running `setInterval` → `JSON.stringify` → IPC → Rust parse. The walk loop then just `continue`s while `!pet_on`.
- Trigger: any session with the window visible and no game running, including with the pet disabled in settings.
- Fix sketch:
  - Derive `shows` through `use_memo` (or keep budget fields in a non-reactive cell) so the render only follows phase changes.
  - Build the native script inside the `use_hook` closure.
  - Skip the clock writes, and stop or don't start the page timers, while `pet_on` is false.

## Comments

- 2026-12-03 — fixed: PetHost: shows/settings/bond behind memos, script built inside the hook, page timers idle while the pet is off. Render-count tests.
