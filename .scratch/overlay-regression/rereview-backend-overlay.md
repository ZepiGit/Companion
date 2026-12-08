# Re-review: fix-ups FU-C, FU-D, FU-E (backend/Win32 + overlay)

Base `d4fb1e8` + uncommitted tree. Code read only; nothing built, run or tested.

## Verdict: CHANGES_REQUIRED

One major (FU-E hidden snapshot-retry wake is never armed; two new tests must fail). M1 and M2 of round 1 are resolved.

## Round-1 findings

### review-backend-win.md

| # | Finding | Status | Evidence |
|---|---|---|---|
| M1 | Host rewrites child `GWL_EXSTYLE` | **Resolved** | `win_overlay.rs:282-300` gates on `may_host_harden_window(pid, own pid)` (`overlay_window.rs:56`); `reassert_hardening` returns early when native windows are active (`win_overlay.rs:309-311`); `NativeWindows::reassert_hardening` only forwards to the shell when no native child (`overlay_windows.rs:634-637`). The only other host-side write, `reassert_loading_topmost`/`SetWindowPos`, was removed; it had no caller at `d4fb1e8` (`git grep`), so nothing host-owned lost hardening. Shell windows (pid == own pid) are still hardened as before. |
| M2 | Grace keeps a dead session | **Resolved** (see watchdog analysis below) | `jungle_tracker.rs:20` `FRAME_TTL`, `CaptureLifecycle::observe_frame` `:97-108`, watchdog cleared in the background branch `:89-90`, re-armed on return `:103-104`, `Err` → `finish_tick` → `Failed` backoff `:127-140`. Tests `foreground_frame_stall_drops_backs_off_and_restarts`, `frame_watchdog_pauses_during_grace_…`, `a_fresh_frame_restarts_the_watchdog`. |
| m1 | Backoff reset before analysis | Resolved | `finish_tick` steps `Frame` only for an `Ok` tick (`:127-140`). Analysis errors still count as `Failed` (accepted variant). |
| m2 | Device-loss check too narrow | Resolved | `augment_capture.rs:212` any `GetDeviceRemovedReason()` error. |
| m3 | `game.cfg` read on UI thread every second | Resolved | `win_overlay.rs:458-486`: one worker per (queue generation, game HWND), consulted only when `quns_d3d == false && reachable == None` (`:527-531`). |
| m4 | Hint never clears | Resolved (residual: modal, see N3) | `overlay_window.rs:110-141` emits `active:false`; consumer `settings/overlay/events.rs:127-136`. |
| m5 | Minimised game counts as foreground | Resolved | `foreground_owner(..., game_available)` `overlay_window.rs:33-53`, `game_available = !IsIconic` in `win_overlay.rs` `foreground_window_owner`. |
| m6 | `EnumWindows` on every miss | Resolved | 500 ms miss throttle `overlay_windows.rs:174-181`. |
| m7 | English log lines | Resolved | `overlay_window.rs:131`, `:162`. |
| m8 | Augment warning repeats fields | Resolved | `augment_overlay.rs:1037-1040` appends only `roi`. |
| m9 | Test gaps | Resolved | New tests listed in the diff: grace failure, expired-grace backoff, watchdog, owner matrix, config once-per-session, hint clear/rearm, `champ_select_and_loading_evidence_do_not_allow_late_attach`. |

### review-overlay-core.md

| # | Finding | Status | Evidence |
|---|---|---|---|
| M1 | rustfmt gate | Resolved per orchestrator (fmt reported clean); lines `cli.rs:985,994,1010-1011` are long but inside a macro rustfmt does not touch. |
| M2 | Test modules mid-file | Resolved | `cli.rs:1129`, `store.rs:1620`, `app.rs:1951` are last items. |
| M3 | Store updated after `window::apply` | Resolved | `apply_live_window` `cli.rs:675-703` sets `set_window_visible` / `set_loadscreen_shown` (+ `request_event_repaint` on loadscreen show) under the lock, drops it, then applies. Both targets and move mode (a `Window` message) go through it; the only other applier, `apply_pending_window` (`cli.rs:663`), is used by the self-test only. |
| M4 | Hidden work stops | **Partially** — see N1: retry wake intended by FU-E is not armed; bridge-expiry wake works (`app.rs:493-501`). |
| M5 | `make_mut` clones per live tick | Not addressed (optional in round 1). |
| M6 | Fade frames deep-copy | Not addressed (optional). |
| M7 | `eprintln!` on broken stderr panics | Not resolved (optional) — `cli.rs:700`, `:784` still `eprintln!`. |
| M8 | Diagnostic inaccuracies | Resolved | `no_window` reason `selftest.rs:555`; comment at `cli.rs:783`. |
| M9 | `focus.kept_on_show` side effects | Partially | Foreground restored (`selftest.rs:539`); first-frame show still unmeasured. |
| M10 | Tests too close to tautologies | Resolved in intent (EOF wake, hidden bridge expiry, retry wake tests added) — but two of them fail, N1. |

## New findings

### Blocker
None.

### Major

**N1 — Hidden jungler snapshot-retry wake is never armed; two new tests fail.**
`crates/companion-overlay/src/store.rs:433` declares `jungler_retry_ms`; the only writes are `= None` (`:504`, `:770`). Nothing ever sets it to `Some` — `commit_jungler_snapshot` (`:823-835`) neither records the retry deadline nor requests a repaint. So `jungler_retry_wake` (`:791-794`) always returns `None`.
- Runtime: a failed first tracker snapshot while the overlay is hidden (lobby/loading) is retried only when the window is shown again — hidden events do not repaint (`cli.rs:932-934`). Same as the round-1 M4 baseline, but FU-E's stated behaviour is absent.
- Gate: `store.rs:1685 failed_snapshot_schedules_a_hidden_retry_wake` (expects one `request_repaint_after(5001 ms)`) and `app.rs hidden_snapshot_retry_wakes_only_at_its_deadline` (expects `repaint_after(0) == 5001 ms`) must fail.
- Fix: do not keep a shadow field. Derive the hidden wake from the page's own retry timer, e.g. `jungler_retry_wake = self.jungler.next_retry_ms()` (expose the `Retry` timer deadline from `JunglerPage`, `jungler_page.rs` ~1429), and in `commit_jungler_snapshot` on `Err` call `ctx.request_repaint_after(wake)` when hidden. If the field is kept, set it in `commit_jungler_snapshot` from the armed timer **and** clear it in `run_jungler` whenever it is due, independent of `next_timer_ms()` — with the current clearing rule (`:768-771`, cleared only inside `if due(next_timer)`), a retry deadline left in the past after the timer was cancelled (e.g. a later successful hydration or a `jungle-tracker` event) would make `repaint_after` return 1 ms forever: a 1 kHz repaint loop in a hidden window next to the game.

### Minor

**N2 — M2 watchdog: when it can fire without a dead session.** `latest()` (`augment_capture.rs:376-421`) releases the held frame and waits `FRESH_FRAME_WAIT` (50 ms) for a new one; with `POOL_BUFFERS = 1` `Ok(false)` means only "nothing new arrived", so "no new frame" and "session dead" are not distinguishable. Analysis per case:
- Static/paused screen, scoreboard, death screen: League keeps presenting every frame in game, and each flip-model present updates the DWM surface, so WGC keeps delivering. **[INFERENCE]** not measured, but no League in-game state stops presenting while the window is foreground.
- Occluded-but-foreground: WGC captures occluded windows; frames continue. [INFERENCE]
- Minimised / alt-tab / overlay in move mode / lock screen: `is_foreground` is `GetForegroundWindow() == game hwnd` (`augment_capture.rs:149-151`), so these take the `paused` path; the watchdog is cleared (`jungle_tracker.rs:89-90`) and re-armed only on return (`:103-104`). No false fire.
- Long tick stall: only checked when `fresh == false`; a stall followed by a fresh frame resets it. No false fire.
- **True exclusive fullscreen** (DWM bypassed): WGC gets no frames → the watchdog fires every 3.5 s + backoff 1/2/4/8/15 s, then a rebuild every ~18.5 s for the whole game, with a start/stop log pair each time. The tracker cannot work there anyway, so the cost is bounded, not per-tick lag.
- Smallest safe rule if this matters: after a session has dropped by watchdog without **ever** delivering a frame twice in the same epoch, stop retrying until the next live binding/epoch (status `unavailable`, "keine Frames im exklusiven Vollbild"). No change needed for normal play.

**N3 — A withdrawn hint leaves the modal open.** `topbar.rs:94-99` opens the modal on the first rising edge (once per app lifetime — it does not reopen on re-raise, good), but `:239` renders it from `fullscreen_open` alone. With FU-C's new `active:false`, a hint raised and withdrawn in the same game (e.g. config fallback raised while the overlay HWND was not yet resolvable, then the z-order probe answers `Some(true)`, `win_overlay.rs:515-531`) leaves the modal on screen while the badge is gone. Fix: render the modal only while `fullscreen() && fullscreen_open()`, or `fullscreen_open.set(false)` in the effect on the falling edge.

**N4 — Backend latch and app flag reset at different moments.** Backend resets the latch only on entering ChampSelect (`lcu_client.rs:584`); the app clears its flag on every `in_game` rising edge (`settings/overlay/events.rs:53-55`). A game entered without ChampSelect (reconnect) after a raised hint keeps the backend latch set, so a real conflict in that game is never re-raised. Pre-existing in spirit, made visible by clearing. Fix: also reset the latch where `in_game` rises (`live_client.rs` ~154-160), or drop the app-side reset and rely on backend clear events.

**N5 — Config worker per session is detached and unbounded in time.** `win_overlay.rs:476-485`: if path discovery hangs (network drive scan), one thread per game leaks; result is ignored for later sessions (correct, `FullscreenConfig::complete` `overlay_window.rs:96-100`). Lock order is fine (cache lock only, never held across `AppState`/emit; publish runs on the UI thread so the try-emit/reset sequence `overlay_window.rs:122-127` is not racy). A failed read is never retried within the session (acceptable). [INFERENCE] hang not observed.

**N6 — Hint flapping.** Clear fires only inside `check_exclusive_fullscreen`, which runs only when League (or its overlay) is foreground and `in_game` (`win_overlay.rs` `on_league_foreground`), so it cannot clear while League is in the background. Raise/clear per focus change requires `quns_d3d` or the z-order answer to alternate; the overlay stays in the topmost band, so `overlay_above_target` is stable once resolved. Remaining flap window: the first ≤500 ms (`overlay_windows.rs:174-181` miss throttle) after the child's windows appear, when `reachable == None` and a stale `WindowMode=0` raises, then the next probe clears — one raise/clear pair per game at most, which triggers N3. [INFERENCE]

### ChildWindows resolve (checked, no defect)
Late-appearing child windows are found at most 500 ms after the last miss (`overlay_windows.rs:174-182`); a respawn calls `set_child`, which replaces the whole `ChildWindows` (`:406-410`), so no handle or miss timestamp survives a new pid; cached handles are re-validated by pid + exact title on each hit (`:171`).

### Hidden repaint deadlines (checked)
`bridge_frame::on_frame` runs in hidden frames (`app.rs:1419` is not visibility-gated) and replaces a due expiry via `after_event` → `set_minimap_expiry(next)`, so a past expiry does not persist; `saturating_sub` → 0 only for one frame. No busy loop from the bridge path. The retry path is the hazard noted in N1's fix.

### Tests
New lifecycle/owner/hint/config tests drive the real state machines (`CaptureLifecycle`, `FullscreenConfig`, `publish_fullscreen_hint`, `ChildWindows::resolve`), not constants. `may_host_harden_window` test (`overlay_window.rs:386-389`) pins a one-line predicate — near-tautological but harmless.
