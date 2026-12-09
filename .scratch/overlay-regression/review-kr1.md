# KR-1 independent review

Verdict: **APPROVED**

What this change does: It checks the real layered-window attributes before trusting the cached native state. Missing or unverified attributes force the existing style/alpha repair without changing geometry, visibility, or topmost planning.

## Findings

No blocker, major, or minor findings in the scoped uncommitted `git diff -- crates/companion-overlay/src/window.rs`. No concrete fix is required.

## Win32 usage

- `crates/companion-overlay/src/window.rs:207-216`: The query runs only when the current extended style contains `WS_EX_LAYERED`. For a non-layered window, `layered_ok` is true; the existing planner still repairs a dropped layered bit when the cache requires it (`window.rs:126-138`). This matches KR-1 rather than introducing layering on windows that never had it.
- `window.rs:209-215`: The alpha output is `u8`; the flags output is `LAYERED_WINDOW_ATTRIBUTES_FLAGS`. Both are initialized and passed as valid mutable output pointers. `None` for the unused color-key output is permitted. `.is_ok()` short-circuits the flag/alpha checks on failure, so an unsuccessful read never counts as verified state. `contains(LWA_ALPHA)` and `alpha == 255` implement the ticket's exact predicate, including its allowance for additional flags.
- Confirmed against the installed, lockfile-pinned `windows` 0.61.3 source: `C:/Users/miche/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/windows-0.61.3/src/Windows/Win32/UI/WindowsAndMessaging/mod.rs:904-907`. The signature is `GetLayeredWindowAttributes(HWND, Option<*mut COLORREF>, Option<*mut u8>, Option<*mut LAYERED_WINDOW_ATTRIBUTES_FLAGS>) -> windows_core::Result<()>`. Its wrapper maps the Win32 BOOL through `.ok()`. The flags newtype is transparent over `u32`, and `contains` checks all requested bits (`mod.rs:4301-4307`). This is also the same query pattern already used by `crates/companion-overlay/src/selftest.rs:654-659`.
- Microsoft's [GetLayeredWindowAttributes contract](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getlayeredwindowattributes) permits null optional outputs and documents failure before `SetLayeredWindowAttributes`, or when layering was set up through `UpdateLayeredWindow`. Treating such failure as unverified, not as success, is appropriate here. The existing [SetLayeredWindowAttributes repair](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setlayeredwindowattributes) remains unchanged at `window.rs:249-258`.

## Reapply behavior and cost

- `window.rs:132-138`: `!layered_ok` adds only a reason to run `style_and_layered`. It does not modify `changed`, geometry/visibility comparison, computed style, or `topmost`.
- `window.rs:249-258,274-282`: A failed attribute read triggers the existing setter. A successful setter can leave the cache populated, but the next apply independently reads the real state again. A failed setter leaves `succeeded` false and removes the cache entry, preserving the existing full-retry behavior.
- **Persistent query failure can cause one reapply on every subsequent mirrored window message. This is acceptable for KR-1.** There is no recursive retry or self-scheduling loop in this change. A successful repair is expected to make the next read succeed under the documented Win32 contract; continued failure must not be hidden behind the cache. [INFERENCE] Actual driver/runtime failure frequency and repair success were not exercised in this review.
- This is per mirrored IPC `WindowMessage`, **not per rendered frame and not per native Windows message**. `crates/companion-overlay/src/cli.rs:1021-1038` assigns pending commands when `windows.next()` produces them and invokes `apply_live_window`. That helper calls the native applier only when a pending command and window exist, then clears the pending command (`cli.rs:708-710,737-738`). The retry tick invokes the helper at `cli.rs:1053-1055`, but an already-consumed command does not apply again. Until a window exists, the helper does not call the native applier. The self-test's separate pending helper has the same consume-on-apply behavior (`cli.rs:690-698`).
- The added successful query path uses stack outputs and performs at most one extra Win32 read per apply, zero when the current window is non-layered. It adds no container, clone, or explicit allocation. [INFERENCE] Wall-clock cost was not measured; no benchmark or runtime performance claim is made.

## Planner tests and scope

- `crates/companion-overlay/src/window.rs:460-474`: The new test supplies identical cached/current style, rectangle, visibility, and command, with `layered_ok = false`. It asserts style repair while geometry remains untouched and the desired style remains identical. Removing only `|| !layered_ok` would make its `assert!(plan.style_and_layered)` fail: every older style-repair condition is false for this input. This is a static red/green argument, not an executed mutation test.
- `window.rs:357-395`: Existing identical-visible and identical-hidden tests pass `true` and retain their complete expected plans, covering the old no-op/only-topmost cases. The remaining existing tests likewise pass `true` and preserve their assertions for changed commands, external geometry/visibility, lost bits, move-mode focus bits, and unrelated styles (`window.rs:398-510`).
- The scoped diff contains only the new planner argument and predicate, query/imports, caller updates, and regression test. The native mutation order, setter values, cache insertion/removal, visibility behavior, and topmost reassertion are otherwise unchanged. The English comment at `window.rs:205-208` explains why cached HWND state cannot establish current layered attributes: handle reuse and external resets.

## Review limits

Read `CLAUDE.md`, KR-1, and the source finding in `review-kimi.md`. Reviewed the scoped diff and connected source without edits to product code, subagents, app launch, cargo/npm commands, tests, builds, or formatters. No executed red/green or live HWND-reuse proof is claimed. Rust language-server inspection was unavailable: `lsp status` reported the configured rust-analyzer binary unusable, so references and the pinned dependency signature were inspected directly. The existing knowledge graph contained legacy Tauri window entries, not the current planner; current source supplied the evidence above.
