# Review: tickets C (+ amendment) and D, backend/Win32 side

Base: `d4fb1e8`, uncommitted working tree. I read the code only. Nothing was built, run or tested.
Files: `companion-win/src/win_overlay.rs`, `companion-backend/src/{overlay_windows,overlay_window,jungle_tracker,augment_capture,augment_overlay}.rs`.
I also read these to trace the callers: `live_client.rs`, `lcu_client.rs`, `game_config.rs`, `host.rs`, `state.rs`, `companion-overlay/src/window.rs`, `companion-app/src/desktop/host.rs` (`set_child` wiring).

## Verdict: CHANGES_REQUIRED

There are no blockers. Two majors need a fix before the next in-game test. M1 is a new side effect on the child's click-through style. M2 is a recovery path that the grace period removed.

---

## Major

### M1 — The backend now rewrites the child's `GWL_EXSTYLE` from another process and races the child's own applier
`crates/companion-win/src/win_overlay.rs:281-293` (`harden_overlay_window`) and `:301` (`reassert_hardening`) now act on real handles. Before this change they did nothing, because `NativeWindow::hwnd` always returned `None`. Now `NativeWindow::hwnd` (`crates/companion-backend/src/overlay_windows.rs:247`) resolves the child's real top-level windows, so `harden_overlay_window` does a `GetWindowLongPtrW` → `| WS_EX_TOOLWINDOW` → `SetWindowLongPtrW` on a window owned by the overlay process.

- `on_league_foreground` reaches this about once per second (`live_client.rs` → `reassert_and_check`), and `on_league_background` reaches it on every background change.
- The child already owns this style. `companion-overlay/src/window.rs:85-93` (`hardened_ex_style`) re-sets TOOLWINDOW and sets or clears TRANSPARENT and NOACTIVATE on every `Window` message. winit rewrites the whole ex-style on each window change and drops TOOLWINDOW for a moment (`window.rs:22-26`).
- If the backend reads the style during that moment and writes after the child's applier has run, the backend writes back a stale value. That can bring back TRANSPARENT/NOACTIVATE just after move mode cleared them. It can also clear them on the normal overlay, which then swallows clicks and can take focus over the game until the child's next message.
- The two processes do not synchronise their read-modify-write. **[INFERENCE]** How often the race hits is not measured. The worst case (a click-eating window over a ranked game) is severe, and the backend write adds nothing.

**Fix:** keep the backend's hardening away from child windows. The child is the only owner of its style. One option is to have `reassert_hardening`/`harden_overlay_window` return early when `native_windows.is_active()`. The other is to stop using `hwnd()` for hardening altogether, since the overlay process now always paints. Keep `hwnd()` for the read-only uses: z-order and the fullscreen hint.

### M2 — The 10 s grace keeps a session that may have stopped delivering frames, and nothing restarts it
`crates/companion-backend/src/jungle_tracker.rs:1659` with `augment_capture.rs:369ff` (`latest`).

- Before this change, every loss of foreground dropped the WGC session. The next time League came back to the foreground, the session was rebuilt, and that rebuild was also the only way to recover a dead session.
- Now a session survives an Alt-Tab of up to 10 s. If the capture item stops producing frames during that time, `latest` returns `Ok(false)` forever, because `TryGetNextFrame` returns nothing and that is not an error. Possible causes are a swapchain or presentation change on Alt-Tab, or a fullscreen to borderless switch that keeps the same HWND and size.
- The tick then only hits the "Keine frische Fensteraufnahme" branch (`:1715-1725`). The lifecycle never sees `Failed`, the backoff never runs, no rebuild happens, and the tracker stays dead until the next live binding or game.
- The status log still says `capturing` (`:1797-1800`), because it only checks `view.is_some()`. **[INFERENCE]** I have not observed such a frame stall. The code has no path that would recover from one.

**Fix:** add a frame watchdog. When the window is in the foreground, the lifecycle is active and no new frame has arrived for `FRAME_TTL` (3.5 s) since the session started or foreground returned, return `Err("Keine Frames seit …")`. That feeds `CaptureOutcome::Failed` and goes through the backoff. Track the timestamp separately from `frame_at`, which the pause branch clears. Add a unit test: active session, foreground, no `Frame` for more than 3.5 s → `Drop` and a backoff entry.

---

## Minor

1. **The backoff reset comes before the analysis, so analysis errors rebuild the session about once per second.** At `jungle_tracker.rs:1661`, `step(Frame)` resets `delay_seconds`/`retry_at` as soon as a frame arrives. Errors that come later in the same tick are also classed as capture failures and drop the session through the `Err` branch at `:1806-1810`: `facts(...)?` (`:1704`), "Systemuhr rückwärts", and the geometry recheck before publish. If one of them persists (for example, `facts` returning "Respawn-Fakt fehlt"), the loop goes start → frame → reset → error → drop → 1 s → start, with "gestartet"/"gestoppt" logged each time. Fix: report `Frame` to the lifecycle only after the tick has succeeded, from the closure's `Ok(Frame)`. Better still, let only capture errors (find/geometry/start/`latest`) count as `Failed`, and let analysis errors set the status without dropping the session.
2. **The device-loss check is too narrow.** At `augment_capture.rs:212`, the device is dropped only for `DXGI_ERROR_DEVICE_REMOVED|RESET`. After a TDR, `GetDeviceRemovedReason` usually returns `DXGI_ERROR_DEVICE_HUNG`. It can also return `DRIVER_INTERNAL_ERROR` or `INVALID_CALL`. Any non-`S_OK` reason means the device is gone. As written, a hung device is reused, every start fails, and the backoff sits at the 15 s cap for the rest of the game. Fix: drop the device on any `is_err()`.
3. **`game.cfg` is read eagerly on the UI thread on every check, even after the latch has fired.** At `win_overlay.rs:463-465`, the config value is computed before `publish_fullscreen_hint`, so it is evaluated each time `on_league_foreground` runs in game, which is about once per second through `reassert_and_check`. This happens regardless of `fullscreen_hint.try_emit()`. The costs are:
   - an `info!("Using cached config …")` line per call (`game_config.rs:122`), which doubles the per-poll line that `minimap_hud` already writes;
   - a file read every 5 s (`CACHE_TTL`);
   - after `PATH_LOOKUP_TTL` (30 s), a registry probe and possibly a drive scan (`probe_config_path`) on the UI thread.

   Fix: pass a closure and evaluate it only when the shell signal and z-order have not already decided and the latch is still armed. Or cache `window_mode == 0` from the live poll's `minimap_hud` read (tokio thread) in an atomic and read that.
4. **The config signal outranks positive z-order evidence, and the UI hint never clears.** `exclusive_fullscreen_signal` (`overlay_window.rs:28`) publishes when `WindowMode == 0` even if `overlay_reachable == Some(true)`. This was intended. But `companion-app/src/settings/overlay/events.rs:127-131` sets `fullscreen_hint = true` and nothing resets it. A stale `game.cfg` therefore leaves a false hint visible until the app restarts. So does a user who switches to borderless mid-session, including through the app's own `set_borderless_windowed`. The parse cache can be up to 5 s stale. The UI side is pre-existing, but this change makes it more visible. Fix: re-evaluate when the round's latch is re-armed and send a clearing event, or say "laut game.cfg" in the hint text.
5. **The overlay owner counts as "League in front" even when the game is minimised.** `foreground_window_owner` / `league_game_is_foreground` (`win_overlay.rs:550-560`) treat any foreground window of the child as Game. Because the child is NOACTIVATE outside move mode, this matters only after move mode: the child can keep focus after interaction ends. If the game window is iconic at that point, the overlay stays visible over the desktop until another window takes foreground. **[INFERENCE]** This is an edge case. Fix: map `Overlay` to Game-like only when `!IsIconic(find_league_game_window())`.
6. **The handle lookup re-enumerates on every miss.** `ChildWindows::resolve` (`overlay_windows.rs:149`) caches only hits. Until the child has created a window, and permanently for a loadscreen window that does not exist, every `hwnd()` call runs `EnumWindows` over all top-level windows while holding the `ChildWindows` mutex. That happens twice per `reassert_hardening` plus once in the hint check, at about 1 Hz and on every focus change. The cost is small: no messages are sent, because the PID is checked before `GetWindowTextW`, and stale handles are re-checked by PID and title. It is still avoidable. Fix: remember a miss for about 1 s, and let `collect` return `FALSE` once a match is found.
7. **The new log lines are in English, but the neighbouring lines in the same module are German.** `overlay_window.rs:34` ("Overlay exclusive-fullscreen hint published") and `:51` ("Overlay foreground owner changed") sit next to "Overlay-Fensterentscheidung". Fix: "Overlay-Vollbildhinweis veröffentlicht", "Overlay-Vordergrundbesitzer geändert".
8. **The augment failure warning repeats client and DPI.** `augment_overlay.rs:1041` appends `client`/`dpi`/`foreground`, but `Capture::start` already includes window, frame, client, dpi, dpi_now, context, size and foreground through `start_inner`. Only `roi` is new. Fix: append only `roi`.
9. **Test gaps.**
   - `late_attach_reshows_without_loading_screen_start_evidence` tests the expression `in_game && !visible`. It does not test the property that matters: `in_game` only becomes true once `gameTime > 0` (`live_client.rs:157`), so the overlay cannot reappear on the loading screen or in champ select. A comment, or a test on the live-client transition, would pin that.
   - There is no test for a `Failed` outcome during the grace period (it must drop and back off), none for "grace expired, then foreground returns inside an active backoff" (it must stay `Idle`), and none for the M2 watchdog.
   - The routing rule "Overlay/Game → no hide" sits inline in `win_event_proc` and `on_league_background`. Only `foreground_owner` itself is tested.

## Checked, no finding
- **Re-show gate.** `in_game` is set only once a valid `gameTime > 0` arrives (`live_client.rs:154-160`) and is cleared when the live API fails. `game_started` is cleared only on entering ChampSelect (`lcu_client.rs:580`). Dropping `game_started` therefore changes behaviour only for late attach. It cannot cause a re-show on the loading screen, in champ select or after the game. `on_league_foreground`'s gate matches `AppState::overlay_visible`.
- **`place_and_show_overlay` vs. the old `show_overlay` body.** Same order and effect: position/size, `set_focusable(interactive)`, `show`, `set_ignore_cursor_events(!interactive)`. `primary_monitor` now falls back to the native implementation (`MonitorFromPoint(0,0, PRIMARY)`).
- **Handle cache.** The PID and the exact title are re-checked on every cache hit (`native_window::matches`), so a recycled HWND from another process is rejected. `set_child(None/Some)` clears both handles, and `ChildRegistration`'s `Drop` and `forget_job` clear the identity. The titles match the child's (`OVERLAY_TITLE`, `LOADSCREEN_TITLE`).
- **Locks and FFI.**
  - No lock is held across emit or await.
  - The `ChildWindows` mutex is held across `EnumWindows`, but the callback only calls `IsWindow`, `GetWindowThreadProcessId`, and `GetWindowText*` on foreign-process windows. None of these sends messages, and the callback neither re-enters `hwnd()` nor panics.
  - The LPARAM points to a stack value that outlives the synchronous `EnumWindows` call.
  - `log_foreground` drops its lock before logging.
- **Capture lifecycle.**
  - While paused, nothing calls `latest`, and the held frame keeps the one-buffer pool full, so WGC copies nothing.
  - The session is dropped on: tracker not wanted, epoch change (`lifecycle.step(false)`), game window gone (`find_game` → Err → drop), and geometry or HWND change (Err → drop).
  - The backoff ladder runs 1/2/4/8/15/15… and is reset by a frame or a new epoch or game.
  - The device is used only on the observe thread. Drop order is session → pool → device → WinRT.
  - The 9-flip acceptance case starts the capture once.
  - `augment_overlay` still uses a device per capture through `Capture::start`, so its behaviour is unchanged apart from the warning text and `pool.Close()` on a session-creation error.
- **Read-only boundary.** The only new contact with the game is window-manager queries: `FindWindowW`, `GetWindowThreadProcessId`, `GetDpiForWindow`, and foreground and iconic state. There are also reads of `game.cfg` and the existing WGC capture. Every new write (`SetWindowLongPtrW`, show/position messages) targets our own windows. See M1 for why that write is still a problem.
- **Log volume.**
  - Jungle status lines are logged only on change.
  - A failed start warns at most once per backoff step.
  - The fullscreen hint logs once per round.
  - The foreground owner logs only on change.

  The one per-tick line is the inherited `Using cached config` (minor 3).
