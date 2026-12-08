# Rewrite regressions on the in-game path (beyond the three parallel tracks)

Read-only audit, 2026-12-08. No build, no test, no launch.

**Baseline.** The last pre-rewrite commit with the full Tauri backend is `0db370c`
(2026-11-11, parent of `3448c1c`, the first rewrite crate). The modules then moved into
`crates/` (`6d676bd`, `5894440`, `1fbadad`). The Tauri shell was removed in `1474460`,
merged with `ccb2889`, and changed after the merge in `3bfbd00` (the bug-hunt fixes and
the one-exe change). The user's build-39 contains `3bfbd00` and `8fe4504`.

**Method.** I compared `git diff 0db370c HEAD -M` for each runtime module pair
(game_watcher, lcu_client, live_client, overlay_window(s), win_overlay, hold_keys,
settings, augment_capture/overlay, loadscreen_manager, native_overlay_bridge,
game_config, and the old `main.rs` setup against `startup.rs`, `inproc.rs`, `host.rs`
and `desktop/host.rs`). I read the four logs, `settings.json`, `.scratch/rust-rewrite/`
and `.scratch/bug-hunt/`. Two read-only scouts mapped every `CommandName`/`EventName`
to its desktop handler and consumer, and checked the documented open items.

**Excluded as faithful ports (checked, same behaviour):**
- The startup task order and settings load (`startup.rs:55-125,215-235` against
  `0db370c:src-tauri/src/main.rs:628-735`).
- The hold-key poller (`hold_keys.rs`, mechanical diff).
- The live poll (its only changes are `sleep_until` cadence and the TTL constants).
- The game_config parse, borderless write and restore.
- The event allowlist and the command allowlist towards the overlay process (they
  match every event the old overlay windows listened to, and every command string the
  overlay crate sends).
- The loading-screen probe on the native path (`overlay_windows.rs:384-387`).
- The watch-channel replay of window state to a restarted overlay child
  (`overlay_windows.rs:134-143`).
- `CommandName` dispatch: all 63 variants have a real arm in `inproc.rs:314-580`, with
  no placeholder and no Windows-excluded `cfg`.

## Findings

| id | severity | old behaviour (rev:path:line) | new behaviour (path:line) | user-visible effect | confidence | status |
|---|---|---|---|---|---|---|
| R1 | major | No renderer switch. The overlay windows always existed (`0db370c:src-tauri/tauri.conf.json` windows `overlay`/`loadscreen`). Until `1474460`, `overlayRenderer_v1="webview"` meant that the Tauri webview overlays draw (`git show 1474460 -- crates/companion-core/src/overlay_cards/native.rs`). | The switch is still shipped: `crates/companion-app/src/settings/overlay/globals.rs:253-272`. Turning it off writes `"webview"` (`settings/overlay/runtime.rs:834-838`), and `"webview"` now means no overlay process at all: `crates/companion-core/src/overlay_cards/native.rs:16-18` and `crates/companion-app/src/desktop/host.rs:611-622` (`if !native { return; }`). The env var `COMPANION_OVERLAY` set to anything other than `native` also disables it (`host.rs:612-619`). The hint text still says "instead of the app windows" (`crates/companion-core/src/settings_model.rs:608-613`). | With the "Natives Overlay (Beta)" switch off, no overlay and no loading screen appear in any window mode. The master switch still shows "on", and no log line or status explains it. A user who reads "Beta" as "keep it off" disables overlays permanently. | high (code) | proven code path. Whether the user's `state.sqlite3` holds `"webview"` is unknown `[INFERENCE]`; read `app_state.overlayRenderer_v1` to confirm. |
| R2 | major | The Tauri overlay/loadscreen windows were created at startup from `tauri.conf.json`, independent of storage. | `wait_for_native` polls `storage.is_initialized()` 1200×50 ms and then returns `false` (`desktop/host.rs:639-661`). The supervisor then returns silently (`host.rs:621-623`) and never retries. A failed storage init publishes only a `status` event (`crates/companion-backend/src/startup.rs:90-99,170-180`). | If SQLite init fails or takes more than 60 s (antivirus scanning the first access, a locked or corrupt `state.sqlite3`), no overlay process runs for the whole session. Nothing is logged, so the cause cannot be seen in `companion.*.log`. | high (code) | proven code path. It did not occur in the supplied logs `[INFERENCE]`. |
| R3 | major (overlaps DiagOverlayVisibility) | The exclusive-fullscreen hint used two signals: QUNS_RUNNING_D3D_FULL_SCREEN, or the overlay's real HWND not above the game in the z-order (`0db370c:src-tauri/src/win_overlay.rs:478-513`, `hwnd_of` at `:284-289`). | The overlay process's windows report no handle: `NativeWindow::hwnd` → `None` (`crates/companion-backend/src/overlay_windows.rs:220-223`). `publish_fullscreen_hint` therefore never evaluates the z-order and decides on QUNS alone (`crates/companion-win/src/win_overlay.rs:493-529`; the code comment at `:503-505` admits this). | In Fullscreen, when Windows reports QUNS_BUSY or ACCEPTS_NOTIFICATIONS instead of D3D_FULL_SCREEN (fullscreen optimizations, flip model), the overlay is drawn under the game and the "use borderless" hint never appears. The user sees nothing and gets no explanation. That matches the "invisible in Fullscreen" report. | high (code), medium (that it explains the report) | dropped behaviour is proven. Which QUNS state the user's machine reports is `[INFERENCE]`. |
| R4 | minor | When no League window is found, the overlay was sized to the real primary monitor (`0db370c:src-tauri/src/overlay_window.rs:48-61`, Tauri `primary_monitor()`). | `primary_monitor()` is `None` everywhere on the desktop path: `NoShellWindow` (`crates/companion-app/src/desktop/host.rs:209-211`), `NativeWindow` (`overlay_windows.rs:225-228`), and `OverlaySwitch` delegates to the shell (`:372-374`). So `target_monitor_bounds` returns `None` (`overlay_window.rs:46-63`) and `show_overlay` keeps the initial 1920×1080 at (0,0) (`overlay_windows.rs:244`; the child itself starts at 320×140, `crates/companion-overlay/src/cli.rs:1018-1031`). | Move mode or preview outside a match on a non-1080p or offset primary monitor covers only the top-left 1920×1080. The user's client is 2560×1440 (log 12-07 22:23:56). Panels placed to the right of or below that area are clipped and cannot be grabbed. In a match the League monitor rect is used, so this does not occur in game. | high (code) | proven code path. The user-visible case is `[INFERENCE]` (not in the logs). |
| R5 | minor | `Capture::start` was the same call sequence; the pool had 2 buffers (`0db370c:src-tauri/src/augment_capture.rs`, pool `CreateFreeThreaded(..., 2, ...)`). | `StartCapture` failed once with `E_INVALIDARG` (`crates/companion-backend/src/augment_capture.rs:280-282`, log 12-07 22:23:54.697). Item creation, the size check and `CreateFreeThreaded` (now `POOL_BUFFERS=1`, `3bfbd00`) all succeeded, otherwise the prefix would be `Capture-Ziel`, `Aufnahme- und Fensterrahmen` or `Frame-Pool`. The observer retries (`augment_overlay.rs:1229-1253`). The next start at 22:23:56.225 worked, and cards were detected at 22:24:45. | One missed capture attempt of about 2 s right after the game took focus. The badges were not lost. | medium | Not a rewrite regression: the call path is unchanged. Cause `[INFERENCE]`: WGC refused to start during the focus or fullscreen/flip transition of the game window. Not reproduced. |
| R6 | minor (pre-existing, observed) | Same `SessionKey` with `queue_id`/`game_id`/`session_key` (`0db370c:src-tauri/src/augment_overlay.rs:67-75`). | `on_live` restarts the session whenever any key field differs (`crates/companion-backend/src/augment_overlay.rs:64-75,604-611`). The live context's `queueId` falls back to the LCU only while the game ids match (`crates/companion-backend/src/live_client.rs:557-563`). | Log 12-07: at 22:25:27.909 `queue_id=None` ended gen 7 and started gen 9, and the return of `Some(2400)` ended gen 9 at 22:25:34. Gen 1→3 at 22:23:56 restarted with no admission change. Each restart hides the badges and drops OCR identity and ratings during a selection. | high (log + code) | Proven, but not introduced by the rewrite. Listed because it happens on the real in-game path. The trigger of the gen 1→3 restart is unproven. |

### Notes (no defect, or no action)

- **N1, configuration, not a bug.** The user's `settings.json` has `loadscreenLive:true` and
  `loadscreenLiveOnly:true`. `presentation_decision` therefore always returns
  `LoadingSuppressed/LiveOnly` for the loading-screen overlay window
  (`crates/companion-backend/src/loadscreen_manager.rs:1534-1536,1635-1639`). The old code
  behaves the same. A missing loading-screen overlay in game is expected with these
  settings and is not part of the visibility regression.
- **N2, already fixed.** In log 12-02 19:04:23–19:04:41 the warning "overlay child failed … os error 2"
  repeats every 5 s. That was the pre-`3bfbd00` separate `companion-overlay.exe`. It is fixed by
  the one-exe change (`desktop/host.rs:663-675`).
- **N3, for DiagOverlayVisibility.** Log 12-07: during the whole KIWI game there is no
  `in_game_foreground` or `foreground_hook` overlay decision. The only `visible=true` entries are `move_mode`
  (22:20:43, 22:24:20, 22:24:36). At the same moments the augment observer reports the game window as foreground
  (22:23:54, 22:24:14, 22:24:39). The two checks use different window lookups.
  `win_overlay::find_league_game_window` matches the class only (`crates/companion-win/src/win_overlay.rs:534-541`).
  `augment_capture` matches class and title `"League of Legends (TM) Client"` (`augment_capture.rs:112`).
  The class-only lookup is unchanged from `0db370c`, so it is not a regression by itself, but it is a
  concrete candidate for the 12-07 gap. 12-08 shows working `foreground_hook` decisions.
- **N4, dead code, cleanup only.** `crates/companion-win/src/win_overlay.rs:145`
  `reassert_loading_topmost` has no caller left. It was replaced by
  `loadscreen_window().reassert_topmost()`. `harden_overlay_window` and `reassert_hardening` are no-ops on
  the native path because of `hwnd() = None` (see R3).
- From `.scratch/rust-rewrite` (STATE.md tickets 29–45 and 62, report.md §7): the live in-game acceptance of the
  native overlay, foreground hook, Z-order, tray and second start was never run. The findings above are the
  concrete gaps that this missing acceptance would have caught. The Riot root-certificate pinning TODO
  (`local_http.rs:22`) is pre-existing and does not affect the in-game path.

## Fix proposals (minimal)

**R1: remove the dead renderer switch (clean cutover).**
- `crates/companion-app/src/desktop/host.rs` `supervise`/`wait_for_native`: start the
  child unconditionally. Keep only an explicit opt-out `COMPANION_OVERLAY=off` for
  diagnostics, and log `tracing::info!` when it is used. Drop the `overlayRenderer_v1` query.
- Delete the switch block `settings/overlay/globals.rs:251-281`, `runtime::change_native`,
  `NativeSwitch`/`value`/`is_native` in `companion-core/src/overlay_cards/native.rs`, the
  `settings.overlay.native*` texts in `settings_model.rs:602-619`, and the
  `OVERLAY_RENDERER_V1` pref key handling in `prefs.rs`. Keep the key name listed as retired
  if the prefs registry needs it.
- Tests to update or delete: `crates/companion-app/tests/overlay_chains.rs:1166-1174`,
  `overlay_ssr.rs:658`, `crates/companion-core/tests/overlay_cards.rs:1730,1769`,
  `crates/companion-core/tests/prefs.rs`, `tests/preview/interaction-manifest.js` and
  `tests/preview/next/overlay.spec.js` (the `overlay-renderer-native` control).
- Test to add: extract `fn overlay_wanted(env: Option<&str>) -> bool` in `desktop/` and
  unit-test that a missing env, an empty env and any value other than `off` start the overlay.

**R2: never give up silently.**
- `wait_for_native` becomes unnecessary after R1. If an opt-out stays, decide it from the env
  only, so the child never waits for storage. The child's own `storage_initialize` call
  already waits for the host (`inproc.rs:639-662`).
- Add `tracing::warn!` on every path where `supervise` returns without a child.
- Test: covered by the `overlay_wanted` unit test above. No storage dependency remains to test.

**R3: give the host the child's window handles.**
- `crates/companion-app/src/desktop/host.rs` `run_child`: after `accept(pid)`, enumerate the
  child's top-level windows with `EnumWindows` + `GetWindowThreadProcessId == pid`, matched on
  the overlay and loading-screen titles from `companion_overlay::cli`. Store them with a new
  `NativeWindows::set_handles(overlay, loadscreen)`, and clear them in the same place
  `forget_job()` runs. Retry the enumeration on the first `Window` message if the child has
  not created its windows yet.
- `crates/companion-backend/src/overlay_windows.rs` `NativeWindow::hwnd`: return the stored
  handle instead of `None`.
- Tests: a unit test in `overlay_windows.rs` that `hwnd()` returns the registered handle and
  `None` after a reset. The existing `publish_fullscreen_hint`/`overlay_above_target` tests in
  `win_overlay.rs` cover the z-order branch once a handle exists. Windows CI (`windows` job)
  runs them.

**R4: real primary monitor on the desktop shell.**
- `crates/companion-win/src/win_overlay.rs`: add `pub fn primary_monitor_rect() -> Option<RectPx>`
  (`MonitorFromPoint(POINT{0,0}, MONITOR_DEFAULTTOPRIMARY)` + `GetMonitorInfoW`,
  `rcMonitor`).
- `crates/companion-app/src/desktop/host.rs:209-211` `NoShellWindow::primary_monitor`: return
  that rect as `(left, top, width, height)`.
- Test: an `overlay_window` test with a fake host whose shell `primary_monitor` is
  `Some((-2560,0,2560,1440))` and no League monitor. It asserts that `show_overlay` in move
  mode sets exactly that position and size on the native window. `host.rs` `FakeHost` already
  supports this pattern; extend it.

**R5: make the failure diagnosable; no functional change needed.**
- `augment_overlay.rs` `observe_loop` warning (`:1247`): attach `client_width/height`,
  `foreground`, and the borderless grant to the `Augment-Beobachtung` warning, so the next
  occurrence shows the window state.
- Optional: treat `E_INVALIDARG` from `StartCapture` as transient and retry once after 250 ms
  before the generic `RETRY`.
- Test: none meaningful without WGC. Keep the existing frame-pool tests.

**R6: do not restart the augment session on an unknown field.**
- `augment_overlay.rs` `on_live` (`:570-611`): build the comparison so that a live
  `queueId`/`gameId`/`gamePatch`/`modeVariant` that is `None` keeps the active session's known
  value (merge with `active.key`). Restart only when a known value conflicts, or when
  `session_key` or the champion changes.
- Test to add (in-module `#[cfg(test)]`, as at `:2951-2959`): an active key with
  `queue_id=Some(2400)` and a live context with `queueId:null` and the same session/champion
  leaves the same generation active. `queueId:450` still restarts it.
