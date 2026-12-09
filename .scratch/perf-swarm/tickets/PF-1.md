# PF-1 — Stop redoing the full Win32 window apply every second

## Why (evidence: `.scratch/perf-swarm/PerfCode.md` item 1)
While League is in the foreground the backend reasserts topmost once per second:
`live_client.rs:169-170` → `companion-win/src/win_overlay.rs` `reassert_and_check` → `on_league_foreground` →
`w.reassert_topmost()` → `companion-backend/src/overlay_windows.rs` `send_modify(|_| {})` even when nothing changed →
pipe `Window` message → overlay child `crates/companion-overlay/src/cli.rs` (~702-744) → `crates/companion-overlay/src/window.rs::apply`
(~127-189), which then runs SetWindowPos (pos/size), ShowWindow, Get/SetWindowLongPtrW, SetLayeredWindowAttributes and a
second SetWindowPos(HWND_TOPMOST) every time. Only the last call is the purpose of the reassert; the rest is wasted
user32/DWM work on every tick. Measured Companion cost is small (~5 % of one core in total), so this is an efficiency
fix, not a proven stutter cause.

## Change (files: `crates/companion-overlay/src/window.rs` only, plus its tests; touch nothing else)
In `window.rs::apply`, remember per HWND what was last applied (rect, visible, interactive, ex-style, layered
attributes). On a call whose rect/visible/interactive equal the remembered ones, skip SetWindowPos(rect), ShowWindow,
SetWindowLongPtrW and SetLayeredWindowAttributes, and only do the topmost SetWindowPos(HWND_TOPMOST, NOMOVE|NOSIZE|
NOACTIVATE) — but only when the window is visible. Re-read GWL_EXSTYLE cheaply (GetWindowLongPtrW) and redo the style
+ layered attributes if the real style lost a hardened bit (League/DWM or another app may reset it), so external
changes still heal. The memory must be dropped when the HWND changes or the window is destroyed (key by HWND value).
Keep `is_visible` / reassert_root_visibility semantics unchanged. English why-comments.

## Constraints
Repo `C:\Users\miche\Desktop\Companion - Kopie`, read `CLAUDE.md`. Another agent is editing
`crates/companion-overlay/src/{app.rs,store.rs,cli.rs,panels/*}` — do NOT edit those. Do NOT run cargo/npm/builds/tests/
formatters (Michel is playing League; a compile causes stutter). Edit only; the orchestrator compiles later. No commits.

## Acceptance
- A repeated identical apply on a visible window performs exactly one SetWindowPos(HWND_TOPMOST); a changed rect,
  visibility, interactivity or a lost style bit performs the full apply as before.
- Pure decision extracted as a testable function (e.g. `fn apply_plan(last: Option<&Applied>, cmd, current_exstyle) -> Plan`)
  with unit tests for: first apply = full, identical = topmost only, identical but hidden = nothing, rect change = full,
  style bit lost = style + layered + topmost.
- Final answer: changed files, the plan function signature, tests added, anything unverified without compiling.
