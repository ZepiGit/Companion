# KR-1 — Overlay apply cache must not trust a reused HWND for the layered attributes

Implementer: Claude Opus 5.5 (high). Reviewer afterwards: GPT 6.1 Sol (high).
Source: `.scratch/overlay-regression/review-kimi.md` (major, `[INFERENCE]`).

## Why
`crates/companion-overlay/src/window.rs` `native::apply` caches the last applied state per numeric
HWND (`APPLIED`, ~:170-186) and only prunes entries whose handle is no longer a window. If a
viewport is recreated and the new window gets the same handle value, the stale entry survives;
`apply_plan` then sees `last.command == command` and a matching style and skips
`SetLayeredWindowAttributes`. A layered window without attributes shows only stale frames (the
self-test already checks exactly this: `selftest.rs` ~:650-660, `window_layered_alpha`). Build 41-46
history: missing layered attributes made the overlay invisible, so this must be impossible, not
just unlikely.

## Change (binding design)
- Do not key on handle identity alone. Feed the real layered state into the pure planner: in
  `native::apply`, when the current ex-style has `WS_EX_LAYERED`, read
  `GetLayeredWindowAttributes(hwnd, None, Some(&mut alpha), Some(&mut flags))` and pass
  `layered_ok = call ok && flags contains LWA_ALPHA && alpha == 255` into `apply_plan` (new
  parameter). Non-layered current style → `layered_ok = true` (nothing to verify; the existing
  style comparison already handles a dropped layered bit).
- `apply_plan`: `style_and_layered` is also true when `!layered_ok`. Nothing else changes.
- Keep it cheap: one extra read per `apply` call (apply runs per mirrored window message, not per
  frame — confirm that and say so in the final answer). No new allocation.
- English comment at the read explaining why the cache cannot be trusted for the attributes
  (handle reuse, external resets).

## Tests
- Pure tests in the existing `window.rs` test module (it already pins `apply_plan`, ~:330-475):
  an unchanged command with matching style but `layered_ok == false` must plan
  `style_and_layered`; with `layered_ok == true` the existing "unchanged → only topmost" cases keep
  their result (update their calls with the new argument). Show the new test fails without the
  planner change.

## Constraints
- Files: `crates/companion-overlay/src/window.rs` only (plus `Cargo.toml` features only if the
  `windows` crate feature for `GetLayeredWindowAttributes` is missing — it is already used by
  `selftest.rs`, so it should not be).
- Git Bash: `cargo +stable-x86_64-pc-windows-gnu …` for check/clippy/test, `-j 6`; `cargo fmt` default.
- Checks: `cargo fmt --all -- --check`; clippy `-D warnings` for `companion-overlay`;
  `cargo +stable-x86_64-pc-windows-gnu test -j 6 -p companion-overlay --lib -- --test-threads=1`.
- Do NOT commit, do NOT touch `CHANGELOG.md`, no app/League launch, no subagents except `m4`
  (read-only scout).

## Acceptance
Final answer ≤12 lines: change with path:line, red→green proof, check result lines.
