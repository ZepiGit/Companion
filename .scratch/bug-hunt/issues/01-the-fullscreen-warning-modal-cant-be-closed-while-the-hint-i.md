# 01 — The fullscreen warning modal can't be closed while the hint is active
Status: resolved
Severity: high
Kind: bug
Confidence: confirmed (traced)
Slice: AppShellState
Type: task

- Location: crates/companion-app/src/topbar.rs:83-87, 221, 225-236; crates/companion-app/src/settings/overlay/events.rs:54, 130
- What: `Topbar` reads the hint without subscribing, and on every render it forces the modal open:
  ```rust
  let fullscreen = state.overlay.facts_peek().fullscreen_hint;
  let mut fullscreen_open = use_signal(|| false);
  if fullscreen { fullscreen_open.set(true); }
  ...
  onclick: move |_| fullscreen_open.set(false),   // #close-fullscreen-warning
  ```
  Clicking "Verstanden" calls `set(false)`. That re-renders `Topbar`, which subscribes to `fullscreen_open` through `*fullscreen_open.read()`. In that render `fullscreen` is still true, so `set(true)` runs before the read and the modal draws again. `fullscreen_hint` is only cleared when the next game starts (`in_game && !was_in_game`, events.rs:54). The modal is `.modal-backdrop`: `position: fixed; inset 0`, 0.7 black with blur, see style.css:3374. It therefore covers and blocks the whole window through the rest of the match, the post-game screen and the lobby. A second problem: because the hint is only peeked, the badge and modal appear, and the badge disappears, only on some unrelated `Topbar` re-render.
- Trigger: the game runs in exclusive fullscreen, so the backend emits `overlay-hint {kind:"exclusive_fullscreen"}` (events.rs:130). The modal opens on the next topbar render. The user alt-tabs and clicks "Verstanden", and nothing happens until the next match starts.
- Fix sketch: open the modal from the hint's rising edge (an effect or event handler that runs once per hint), not on every render. Make the hint a reactive signal so the badge follows it too.

## Comments

- 2026-12-03 — fixed: Topbar: hint is a reactive memo; the modal opens once on the hint's rising edge and "Verstanden" closes it while the hint stands. Test the_fullscreen_warning_closes_while_the_hint_stands.
