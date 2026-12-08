# Jungle tracker: in-game lag and missing visual output (diagnosis, read-only)

Scope: release build-39 (contains `3bfbd00`, 2026-12-03 07:48 +0100; build-39 was synced
later that morning). Nothing was built, run or edited. "Proven" means the code path or log
line shows it. `[INFERENCE]` means plausible but not measured on this machine.

## 0. Facts that frame the ranking

- **The tracker game.** `companion.2026-12-08.log`: 00:04:58 `in_game_foreground`, and the
  augment decision shows `CLASSIC queue_id=420 map_id=11` (ranked Rift). The 12-07 game was
  Mayhem (`KIWI`, 2400, map 12). There `prepare_live` rejects the tracker
  (`jungle_tracker.rs:605-614`, "Nur klassisches Summoner's Rift"), so it never captured.
  The lag report therefore belongs to the 12-08 ranked game.
- **The tracker logs nothing while observing.** The observe loop has no `tracing` call. The
  only ones in the file are `:309`, `:982`, `:1127` and `:1188`. Status changes go out only
  as `jungle-tracker` events (`set_status`, `:1328-1354`). Its capture starts, failures and
  restarts in the real game are therefore **not in the logs**.
- **The window flapped during the game.** In the 12-08 log the overlay window switches
  `visible=true reason="foreground_hook"` ↔ `visible=false reason="not_foreground"` nine
  times between 00:05:09 and 00:06:12, with gaps of 0.4–20 s. The tracker applies the same
  foreground test (`augment_capture::is_foreground`, `GetForegroundWindow() == hwnd`).
- **Speech worked, so the data path worked** (details in Q4). Backend snapshots that carry
  sightings reached the overlay process. Missing visuals are a window/paint problem, not
  missing data.

## 1. Ranked causes of the lag

### R1: An always-on WGC capture session on the League window, read through a second D3D11 device 6×/s. Confidence: medium. Mechanism proven, impact on the game `[INFERENCE]`

Evidence:
- Capture mechanism: Windows.Graphics.Capture on the game **window**
  (`augment_capture.rs:259` `IGraphicsCaptureItemInterop::CreateForWindow`). It uses its own
  `D3D11CreateDevice` (`:237`), a free-threaded frame pool sized to the **whole window
  frame** (`:264-269`, `size` = `item.Size()` = DWM frame, 2560×1440 here) with
  `POOL_BUFFERS = 1` (`:72`). The cursor is off (`:274`). The yellow border is off only if
  `RequestAccessAsync(Borderless)` grants it (`:277-279`, `:478-482`).
- Region: only the minimap ROI is read back. `capture_roi` is at `jungle_capture.rs:42-63`
  and the View is built at `jungle_tracker.rs:1312-1318`. The ROI goes
  `CopySubresourceRegion` → staging → `Map(D3D11_MAP_READ, 0)` → packed copy into a reused
  `Vec` (`augment_capture.rs:395-410`). ROI side = `compute_side(1440, MinimapScale)`
  (`jungle_capture.rs:66-77`): 277–557 px, 376 px at the default scale 1.3. That is
  about 0.3–1.2 MB of readback per tick.
- Cadence: `CV_TICK` = 166.67 ms ≈ 6 Hz (`jungle_tracker.rs:22`, sleep at `:1662-1664`).
  `latest()` (`augment_capture.rs:301-338`, `take_newest` `:435-476`) releases the frame it
  held since the previous tick. Only then can DWM copy one new **full-window** frame (≈14.7
  MB GPU copy) into the single buffer. The thread polls with `sleep(1 ms)` for up to 50 ms
  (`:73-75`, `:474`). `MinUpdateInterval` is not set anywhere (grep over `crates/`).
- Lifetime: the session lives as long as League is foreground, the master switch is on,
  live data is fresh and the tracker is enabled. In practice that is the whole game.

Per-tick cost: CPU and bandwidth are small. One DWM full-frame copy, one cross-device ROI
copy and one **blocking** `Map` without `D3D11_MAP_FLAG_DO_NOT_WAIT` on our device (it stalls
only our thread). The suspected cost to the *game* is a different one `[INFERENCE]`:
- While a WGC session targets the game window, DWM keeps a capture path on the game's
  swapchain. The game may lose eligibility for independent flip / direct scanout (PresentMon
  "Hardware: Independent Flip" → "Composed: Flip"). That costs a frame of latency, breaks
  VRR pacing and causes visible micro-stutter on a high-refresh panel.
- 6×/s, the game's GPU queue interleaves with a second process's device: DWM's copy plus
  our copy and readback.

This is the only part of the tracker that touches the game's presentation path
continuously. That makes it the most likely cause of game-side stutter. It is not a
regression: the old tracker had the same session (see Q5).

Fix (measure first, D-46):
1. **Measurement (no code):** run PresentMon on `League of Legends.exe` with the tracker off,
   then on, with overlays hidden in both runs. Compare `PresentMode` and the variance of
   `MsBetweenPresents`. Repeat with the overlay shown (R3). This settles R1 vs R3.
2. If PresentMode flips to Composed, the only lever is to shorten the session's lifetime
   (R2's lifecycle work) or lower the read duty. A minimal experiment is
   `jungle_tracker.rs`, `observe_loop`: a config-free constant that cuts `CV_TICK` to 333 ms
   while no sighting is held, compared under PresentMon. Setting `MinUpdateInterval` (Win11
   24H2 `GraphicsCaptureSession`) in `augment_capture.rs::Capture::start` is redundant with
   the held single buffer and is not expected to help.
3. Tests: none can prove the game-side effect. Keep `take_newest`'s existing unit tests and
   add none until the measurement shows a cause.

### R2: The capture is torn down and rebuilt on every error, with no backoff. Each rebuild creates a new D3D11 device and a new WGC session on the game. Confidence: code path proven. Occurrence partly evidenced (foreground flaps). Impact `[INFERENCE]`

Evidence:
- Any `Err` in a tick sets `view = None` (`jungle_tracker.rs:1654-1660`). That drops
  `Capture`: `session.Close`, `pool.Close`, and the device is released
  (`augment_capture.rs` Drop, just above `Capture::start`). The next current, foreground
  tick (166 ms later) calls `View::start` (`jungle_tracker.rs:1521`) again:
  `D3D11CreateDevice`, `CreateForWindow`, a new frame pool, `RequestAccessAsync(...).get()`
  (blocking WinRT round-trip) and `StartCapture` (`augment_capture.rs:237-283`).
- Error sources inside a tick:
  - not foreground (`:1500-1503`)
  - client geometry ≠ live binding (`:1496-1499`)
  - `latest()` errors such as "Aufnahmegröße geändert" when `ContentSize` ≠ the session
    size (`augment_capture.rs:~310-316`)
  - window state re-checked at the 1 s emit (`:1615`, `:1641`)
  - `View::start` failures themselves
- There is **no backoff**. The sibling `augment_overlay` waits `START_BACKOFF = 15 s` after a
  failed start (`augment_overlay.rs:32`). On 12-07 22:23:54.697 that sibling hit
  `Capture-Start: Falscher Parameter (0x80070057)` on this exact PC, so start failures are
  real here. A persistent start or read failure in the jungle tracker would recreate a D3D11
  device and a capture session about 6×/s for as long as it lasts. Nothing would show in the
  logs.
- Each of the nine foreground flaps on 12-08 (00:05:09–00:06:12) cost one teardown plus one
  full rebuild on the way back. Each rebuild also publishes an `unavailable` snapshot with
  `clear=true` (`set_status`, `:1328-1354`), and the estimator and observations are reset
  (`:1655-1659`).

Cost: device creation is kernel/driver work, typically tens of ms on our thread. Starting a
capture on a fullscreen swapchain reconfigures DWM's path for that window. `[INFERENCE]`:
each start is a one-off hitch in the game. A churn loop would cause stutter at that rate.

Fix (minimal, file `crates/companion-backend/src/jungle_tracker.rs`, `observe_loop`):
- Split "pause" from "failure". On *not foreground* keep `view` (the held single buffer
  means DWM copies nothing while we do not read) and skip the read. Drop it only after a
  grace period (e.g. 10 s) or on a geometry or window change.
- After a start or read failure, back off like `augment_overlay` does: 1 s, doubling up to
  15 s, reset on the first good frame. Keep the device: move the `ID3D11Device`/WinRT device
  out of `Capture` into a reusable holder, so a session rebuild does not recreate it. That
  change lives in `augment_capture.rs` and needs a `Capture::start_with(device, …)` variant.
- Add one `tracing::info!` per tracker status transition (in `set_status`, and where `view`
  is created or dropped), like augment's "Aufnahmeentscheidung". The next field report then
  shows starts, stops and reasons.
- Tests: extract the restart decision into a pure helper. Example: `fn capture_action(state,
  event, now) -> Keep|Drop|Restart{at}`, or a small `CaptureLifecycle` with an injected
  clock. Pin these cases:
  1. a not-foreground tick inside the grace period keeps the session;
  2. three consecutive start failures schedule restarts at +1/+2/+4 s and cap at 15 s;
  3. a good frame resets the backoff.
  Add a unit test in `jungle_tracker.rs`'s test module (pure, no WGC).

### R3: The overlay process repaints a monitor-sized, topmost, transparent GL window at 30 Hz, driven by the tracker, and deep-clones its store on fade frames. Confidence: mechanism proven. Game impact `[INFERENCE]`. Depends on whether the window was shown.

Evidence:
- The overlay window covers the whole League monitor (`overlay_window.rs:46-60`,
  `target_monitor_bounds`): 2560×1440. It is transparent, always-on-top and
  mouse-passthrough (layered) (`cli.rs:1017-1031`), and drawn by the glow renderer.
- Danger card pulse: `request_repaint_after(PULSE_FRAME)` = 33 ms (`app.rs:1456-1464`,
  `jungler.rs:24-30`). The comment there says it plainly: "A danger card glows for as long
  as the jungler stays missing, most of a game, and each frame repaints the whole overlay
  over the running game."
- Heat cross-fade: 350 ms at 30 Hz after each probability update. The backend emits about
  1 Hz (`jungle_tracker.rs:1614`), and fade frames run through `jungler_wake`
  (`store.rs:772-778`, `jungler_page.rs:274-275`, `:1008-1042`). About 35 % of the time is
  spent at 30 Hz.
- Every due fade or timer frame calls `touch()` (`store.rs:755-766`, `:520-522`). That
  changes the revision, so the frame takes a full `OverlayState` clone (`app.rs:1191`).
  Every received payload is stored as a deep `serde_json::Value` (`store.rs:83-86`
  `Parsed.raw`), including the `live` tree with `allPlayers` and the event list that grows
  all game. On top of that, the heat canvas is re-rasterized on the CPU (minimap-sized) and
  re-uploaded (`panels/heatmap.rs:41-53`, `:81-84`, `:97-119`).
- Neither `repaint_after` (`app.rs:485-501`) nor the pulse request checks
  `window_visible()`. Only the heat *paint* does (`app.rs:646-654`). `[INFERENCE]`: whether
  eframe/winit actually runs frames for an `SW_HIDE` window was not verified.

Cost: in our process it is CPU (clone plus raster, roughly 1–5 ms per frame, `[INFERENCE]`)
plus one full-surface GL present. In the game, `[INFERENCE]`: while this window is shown it
overlaps the game. DWM must compose it every time it presents, and the game cannot use
independent flip. That is the same symptom as R1, and it holds for the whole game because
the jungler is MIA most of the time. The flapping `visible=true` periods on 12-08 mean the
window was shown at times even though the user saw nothing (the visibility investigation
owns why).

Fix (overlay crate, minimal):
- `app.rs` `update`: request `PULSE_FRAME` only if `self.state.window_visible()`. In
  `repaint_after`, return `IDLE_REPAINT` when the window is hidden (skip `jungler_wake`).
- `store.rs` `run_jungler`: stop fade frames from bumping the global revision. Either keep a
  separate jungler revision and copy only `jungler` into the frame's state, or make
  `Parsed.raw` an `Arc<Value>` so `OverlayState::clone` is shallow. The Arc change is the
  smaller one and helps every frame.
- Tests:
  - `store.rs` test: after `run_jungler` with a due fade frame, `Arc::ptr_eq` on the cloned
    `live.raw` holds (Arc variant), or `revision()` is unchanged (split-revision variant).
  - `app` test: `repaint_after` with `set_window_visible(false)` and a danger card returns
    `IDLE_REPAINT`.

### R4: Vision CPU (detector). Confidence: high that it is not the cause. Not proven by timing.

- It runs on a dedicated std thread named `jungle-tracker` (`jungle_tracker.rs:1177-1190`)
  at normal priority. It does not touch tokio. Per tick it takes the tracker mutex a few
  times for short holds (`:1403-1407`, `current()` `:1356-1371`), publishes at 1 Hz, and
  never holds a lock while capturing.
- `detect` (`jungle_vision.rs:696-710`) works on the ROI only:
  - red mask plus three 3×3 morphology passes over ROI pixels (`:714-747`);
  - prefix and summed-area tables, then a ring response over 3 scales (`RING_SCALES`
    `:47`) with tile-skip and bound-skip. `bound_skip = true` in release (`:786`), which is
    the shipped speed-up from `3bfbd00`;
  - at most 64 candidates (`:46`). Each candidate is matched against each roster template
    and variant with `tm_ccoeff_normed` and a 30×32 histogram correlation over a face of
    about 17×17×3 px (`:978-1060`).
- Buffers (`pixels`, mask, prefix, responses, faces) are reused across ticks. The only
  per-tick allocations are small Vecs: `centers`, `kept`/`vals`/`order` per candidate, and
  `assigned`.
- Estimate: under 5 ms per tick, i.e. under 3 % of one 7800X3D core at 6 Hz. There is no
  busy loop. The only polling is the bounded 1 ms sleep in `take_newest`.
- Fix: none needed.

### R5: Speech. Ruled out as a lag source.

SAPI 5 `ISpVoice` runs on its own `speech` thread in the **overlay** process
(`speech.rs:1-12`, `:571-573`). Its input is one utterance per alert (an `appeared`/`moved`
alert with a 3 s rearm, `jungle_tracker.rs:1199-1226`). It is not on a hot path.

## 2. Answers to the questions

**Q1 Capture.**
- Mechanism and region: WGC on the game window. A full-window frame pool with 1 buffer; only
  the minimap ROI is copied to staging and read back. Cursor off, border off when granted
  (lines in R1).
- Cadence: 6 Hz (`:22`).
- Not foreground: no capture. `Err` comes before `View::start` (`:1500-1503`), and an
  existing session is dropped (`:1654-1660`).
- Not in game or live data stale: `current()` is false (`:1356-1371`). Everything is dropped,
  including `winrt`, and the thread idles at 200 ms (`:1408-1438`).
- Non-Rift modes are rejected (`:605-614`).

**Q2 Per-tick cost.** One DWM full-window copy and one ROI readback of 0.3–1.2 MB. There is
no full-frame CPU copy and no resize. Detector costs are as in R4. The thread is dedicated
at normal priority. There are no busy loops, and lock contention is negligible.

**Q3 Why the game stutters.** Ranked R1 (capture session on the game's swapchain), then R2
(device/session churn per error or flap), then R3 (topmost transparent monitor-sized overlay
presenting at 30 Hz). Cursor capture is off. The yellow border depends on
`RequestAccessAsync`; the user reported no border. Speech is excluded (R5).

**Q4 Visual data path.**
- Backend:
  - `jungle-tracker` event published at most 1×/s while tracking, with `status`,
    `probability` (heat cells), `jungler` (card) and `sighting` (alert)
    (`jungle_tracker.rs:1614-1651`);
  - plus status-only events from `set_status`.
- Overlay process:
  - the pipe task receives events independently of frames (`cli.rs:796-806`, `:820-853`);
  - `store.rs:613-622` calls `jungler.accept`, then `consider_callout`;
  - `consider_callout` speaks via SAPI (`store.rs:958-981`), gated by `overlays_allowed()`
    (`:1465-1467`).
- **Speech is triggered in the overlay process, so the overlay process and its pipe were
  alive and receiving tracker snapshots with sightings while the window looked empty.**
- Visual output needs the window shown:
  - the heat layer paints only if `window_visible()` (`app.rs:646-654`);
  - the card goes through the panel gate;
  - the window is shown and hidden only by host `Window` messages
    (`SW_SHOWNOACTIVATE`/`SW_HIDE`, `cli.rs:635-641`).
- The missing visuals are therefore a window-visibility or paint problem, not missing data.
  Hand-off to the visibility investigation.

**Q5 Pre-rewrite (`5894440^:src-tauri/src/…`).** Same `CV_TICK` (`jungle_tracker.rs:24`),
same dedicated `jungle-tracker` thread (`:1181-1182`), same ROI plus `CopySubresourceRegion`
(`augment_capture.rs:364`), same teardown on not-foreground (`:1496`). The difference was the
pool: **2 buffers, each frame closed at once** (`augment_capture.rs:249-252`), and one
`TryGetNextFrame` per tick (`:284`). DWM therefore refilled both buffers continuously; this is
ticket 47, "three copies per tick". `3bfbd00` changed this to 1 held buffer and one copy per
tick, and it is in the shipped path (`augment_capture.rs:72`, `:301-338`). The detector
speed-up is also active in release (`jungle_vision.rs:786`).

The old overlay was a WebView2 page whose danger glow and fade were CSS animations
(`jungler.rs:11-17`). `[INFERENCE]`: those ran at compositor rate, likely higher than today's
30 Hz cap.

**No cadence, ROI or threading regression was found in the tracker itself.** What is new is
the egui overlay's whole-store clone on fade frames (R3), which tickets 20/24 only partly
removed. The no-backoff restart (R2) is unchanged from the old code; it is not a regression,
but it is still a defect.

**Q6 Default and gating.**
- Default **off** (`Config::default` `enabled: false`, `jungle_tracker.rs:33-41`). The pref
  key is `jungleTracker_v1` (`:18`), loaded in `load_config` (`:240-268`) and written in
  `set_jungle_tracker_config` (`:272-311`).
- Off means `on_live` returns at once (`:482-484`), and the observer drops the capture,
  WinRT, detector and assets, then idles at 200 ms (`:1408-1438`). **The capture stops
  completely.** Only the parked thread remains (`spawned` is never reset, `:1179`).
- Its other gate is the overlay master switch, via `current()` and `on_live` (`:1358`,
  `:486`).

## 3. Suggested order

1. Add tracker status and capture start/stop logging (R2). This costs nothing and makes the
   next report diagnosable.
2. Run the PresentMon A/B: tracker off/on × overlay hidden/shown. This decides R1 vs R3.
3. Add the R2 lifecycle (grace period, backoff, device reuse) and the R3 overlay gating
   (visibility-gated 30 Hz, shallow store clone), each with the tests listed above.
