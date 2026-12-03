# 36 — Window jobs that assume the UI thread run concurrently on the blocking pool
Status: resolved
Severity: low
Kind: concurrency
Confidence: likely
Slice: BackendPersistence
Type: task

- Location: crates/companion-backend/src/overlay_window.rs:73-82, 88-125; crates/companion-backend/src/loadscreen_manager.rs:1590ff (`sync_window`); crates/companion-app/src/desktop/host.rs:118-121
- What: `on_ui_thread` and `sync_window` are written for serialized execution on the UI thread ("Only the UI thread guarantees this"). The production `DesktopHost::run_on_main_thread_boxed` is `self.runtime.spawn_blocking(job)`, so queued jobs run in parallel. Each `show_overlay`/`hide_overlay` job reads `overlay_visible()` and then acts with no lock held. A show job can decide "visible", a later hide job can hide, and then the show job's `w.show()` lands last. With `NativeWindow` the last writer wins.
- Trigger: Quick toggles such as preview on then off (`shell_commands::preview_overlay`), or move mode off right after on. The overlay stays visible against the state until the next show/hide call. `sync_window` mostly guards itself with the revision check, but two jobs that change nothing can both run `show_at_bounds` and `schedule_pulses`.
- Fix sketch: Make the host's main-thread jobs run in order (one dedicated thread or an mpsc worker). Or take a short mutex around the evaluate-and-apply step in `on_ui_thread`.

## Comments

- 2026-12-03 — fixed: run_on_main_thread serialized by a process-wide turn lock with same-thread reentrancy; deadlock review done.
