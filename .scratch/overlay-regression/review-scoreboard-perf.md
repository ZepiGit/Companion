# Review: Scoreboard geometry (SB-1), item diff inside the scoreboard (SB-2), PF-1, PF-2

Scope: the uncommitted working tree without the jungle "active until" changes. Read-only review; nothing was
compiled or run. Checked against SB-1 (with Michel's later rule: visibility = key only, detection once per
client size × GlobalScale, persistent `scoreboardGeometry_v1`, replayed at game start), SB-2 + DESIGN-1 §0/A/B.3/B.4/C.6,
PF-1, PF-2.

## Verdict: CHANGES_REQUIRED

Two blockers: (1) the PF-2 readback ring stops the one-shot scoreboard probe from ever learning a geometry, so the
new item diff never appears; (2) the ring hands out pixels captured before a pause, and the jungle tracker stamps them
as current.

---

## Blockers

### B1 — The probe can never succeed: its single `latest()` call always hits the ring warm-up
- `crates/companion-backend/src/scoreboard_probe.rs:143-147` starts a fresh `Capture`, calls `latest()` once and
  treats `Ok(false)` as failure ("kein frischer Frame").
- `crates/companion-backend/src/augment_capture.rs:255-268` (PF-2): the first `enqueue()` leaves `pending == 1`, and
  `read_slot()` returns `None` until `pending > 1`. The first call of every new session therefore returns `Ok(false)`.
  The ring's own unit test (`warmup_and_success_keep_only_the_previous_tick_pending`) pins this.
- Runtime effect: every Tab press logs `Scoreboard-Erkennung fehlgeschlagen grund=kein frischer Frame` once and stores
  nothing. Nothing gets cached, `placement` never receives a geometry, and the item diff is never drawn on any machine.
  The free panel is gone, so the whole feature is invisible.
- Fix: loop like the jungle calibration (`jungle_tracker.rs:526-539`): call `latest()` every ~20 ms until it returns
  `Ok(true)`, with a deadline of about 1 s, and check on each pass that the key is still held and the generation is
  unchanged. Alternative: add a blocking one-shot `Capture::snapshot` that maps without DO_NOT_WAIT, for this cold
  path only. Add a probe test with an injected capture closure that returns `false` first and `true` later, so a
  regression like this fails in CI.

### B2 — Pixels from before a pause come back as "fresh", and the jungle tracker stamps them with the current time
- Ring: `latest()` enqueues only when a new frame arrives and always reads the *previous* slot
  (`augment_capture.rs:255-268, 508-529`). Nothing limits how old that slot may be.
- `jungle_tracker.rs:1725-1731` returns early while League is not in the foreground (`paused`) and never calls
  `latest()`. The ROI copied on the last tick before alt-tab stays pending. After the return, which can be minutes
  later, the first `latest()` returns that old copy as `Ok(true)`, and the tracker stamps the sighting with
  `unix_ms()` at call time (`:1731`). Result: the enemy jungler is shown as "seen just now" at a position from before
  the pause. The tracker invents up-to-date information, which breaks DECISIONS D-04.
- The same contract change affects `augment_overlay.rs:1360` and `relic_tracker.rs:767`. The removed doc text said
  "pixels about as old as the call, the time callers stamp them with"; none of the callers was adapted.
- Fix (inside `augment_capture.rs`, public API unchanged): record an `Instant` per slot in `enqueue`. In `copy_region`,
  drop a read slot older than a bound (e.g. 400 ms, a bit more than two jungle ticks) and return `Ok(false)` instead.
  Also reset the ring when `take_newest` finds no new frame for longer than that bound. Unit-test the age rule on
  `ReadbackRing` with injected instants.

---

## Major

### M1 — DO_NOT_WAIT without `Flush()` can starve the readback [INFERENCE]
- `augment_capture.rs:508-529` queues `CopySubresourceRegion` on the immediate context and maps the older slot a tick
  later with `D3D11_MAP_FLAG_DO_NOT_WAIT`. Nothing submits the command buffer in between: the device does no other work
  and nothing presents.
- Whether a busy DO_NOT_WAIT `Map` flushes depends on the runtime and the driver. If it does not, every Map returns
  `WAS_STILL_DRAWING`, the next `enqueue` drops that slot (`:256-258`), and the tracker never gets pixels again. The
  same applies to `lifecycle.observe_frame(…, fresh=false)` (`jungle_tracker.rs:1730`) if repeated `false` counts as a
  stall and restarts the view, which also resets the ring [INFERENCE].
- Fix: call `self.context.Flush()` right after the copy. It is cheap, does not block, and is the standard pattern for
  async readback rings. Before closing PF-2, confirm on the live machine that `latest()` returns `true` most of the time.

### M2 — The overlay keeps a stale geometry after a HUD scale change or in the next game
- The overlay only overwrites `scoreboard_geometry` when an event arrives (`companion-overlay/src/store.rs:615-617`).
  The backend emits only when a geometry exists (`scoreboard_probe.rs:83, 88-96`). `on_game_end` (`:39-45`) resets
  backend state but sends nothing.
- Case: same client size, different `GlobalScale` (changed mid-game, or a new game after changing the HUD). `on_live`
  sees a new `cache_key`, finds no entry, sets `geometry = None` (`:75`) and does not replay. The overlay still holds
  the old geometry, the size check in `placement` passes, the 6 % row check passes, and the values are drawn misplaced
  over League's own pixels on every Tab press until a new detection succeeds. With B1 that is never.
- Fix: emit `scoreboard-geometry` with `null` whenever the geometry becomes unknown (key change without a cache entry,
  and game end). The overlay already maps `null` to `None` through `from_value(...).ok()`. Also put
  `globalScaleMilli`/`cacheKey` in the payload so the overlay can reject a geometry that does not match the current
  HUD. Additive field; extend the README/contract row.

### M3 — The renderer places values from the event's client origin, not the live one
- `item_diff_scoreboard.rs:26-35`: the size is compared with the live client rect (`app.rs:1273-1274`), but the
  position comes from `geometry.game_client_rect_px.{x,y}`. That origin was sent only when the cache key changed or at
  a replay.
- In windowed mode, moving the League window or switching monitors changes the origin while the size stays the same.
  The values then land beside the scoreboard. The A.6 window-bounds check only catches the case where they leave the
  overlay window entirely.
- Fix: pass the live `hud.gameClientRectPx` origin (already computed in `app.rs:1273`) into `placement` and keep the
  event's rect only for the size check, or drop it from the check.

### M4 — The persistent cache comes from one unconfirmed frame and can never be invalidated
- `scoreboard_probe.rs:140-149, 170-180`: one frame taken 150 ms after the key press is detected and written to
  `scoreboardGeometry_v1` for good. Nothing confirms or expires it.
- Risks: a frame from League's opening animation that is consistent but shifted [INFERENCE: the animation was not
  examined], or a League patch that moves the scoreboard. A wrong geometry then sits misplaced over League's own
  numbers in every future game. There is no recovery path short of a full settings reset or a database edit, and the
  row check in `placement` cannot detect it.
- Fix (decision for Michel, compatible with "once per size × scale"): require two identical detections from two frames
  about 100 ms apart in the same press before persisting. Also either add the game's major.minor version to the key
  (`2560x1440@550@15.24`) or add a "forget scoreboard placement" action.

### M5 — PF-1 dedupe no longer heals geometry or visibility that changed outside `apply`
- `window.rs:113-140, 183`: the skip decision for SetWindowPos/ShowWindow compares only against the *cached command*.
  Only the style is read back (`GetWindowLongPtrW`).
- Things outside `apply` that change the window are no longer corrected by the once-per-second reassert:
  - winit handling `WM_DPICHANGED` resizes the window to the suggested rect when `SetWindowPos` moves it onto a monitor
    with a different DPI [INFERENCE: winit default behaviour]. The host then sends the same rect, the call is skipped,
    and the overlay keeps the wrong size or offset until the rect changes.
  - The loadscreen viewport has no `reassert_root_visibility`. eframe shows it after its first painted frame
    (`cli.rs:755-761` documents this). A hidden-snapshot `apply` that ran before that frame is cached, so later
    identical hidden snapshots are skipped and the loadscreen stays visible [INFERENCE: depends on timing].
- Fix: derive `geometry_and_visibility` from a cheap readback as well: `GetWindowRect` (DWM frame not needed, the
  overlay has no frame) and `IsWindowVisible`, compared with the command. Both are plain queries with no DWM work, so
  the perf gain is kept.

### M6 — SB-2 acceptance is still open: red-side mapping not verified
- DESIGN-1 A.8.1 requires one recorded red-side check before SB-2 closes. `item_diff_scoreboard.rs:58` says so, and
  the CHANGELOG says the "Live-Red-Side-Abgleich … steht noch aus". If League places ORDER on the left, every red-side
  game shows each player's value in the opposing half. Keep the ticket open until a screenshot of a CHAOS game is on
  record.

---

## Minor

- `scoreboard_probe.rs:143`: `start_with(..., borderless=false)`. The one-shot probe can make Windows draw the yellow
  capture border around League; the jungle tracker passes `true` (`jungle_tracker.rs:1452`).
- `scoreboard_probe.rs:49-57`: every live tick (1 Hz) parses `game.cfg` again through `minimap_hud()` (the jungle
  tracker already does the same per tick) and runs two SQLite reads (`overlayHold_v1`, `itemdiff_v1`) on the live
  poll path. Read them only when the session or key changes, or take them from the values the jungle tracker already
  has.
- `theme.rs:661, 674`: `malgunbd.ttf`/`malgun.ttf` (12.6 + 13.5 MB here) are read and stored again under new
  `font_data` keys, although the Hangul fallback (`theme.rs:841-842`) already loads the same files. That is about
  26 MB of duplicate heap in the overlay process plus a synchronous read at startup. Reuse the existing Hangul
  entries. Seg/Arial are enough for the Latin chain.
- `theme.rs:512-515`: the new `league_sans` fn was inserted under `css_mono`'s doc comment, so that doc now describes
  the wrong function.
- Leftovers of the old panel that users see:
  - `overlay_cards/illustration.rs:359-380` still draws the free panel (title, kills, sums).
  - i18n `settings.preview.anchor.itemdiff` still says "Below scoreboard, top left".
  - `README.md:598-600` describes "sechs Itemslots plus Trinket … und Kills".
  - The new card description is correct in all four languages.
- `crates/companion-core/tests/fixtures/scoreboard/` (6.9 MB, two PNGs) is untracked. Without it,
  `tests/scoreboard.rs` fails on a clean checkout or in CI. `local_occlusion_regressions`
  (`tests/scoreboard.rs:75`) reads from `.scratch` and silently does nothing in CI; either ship the fixture or drop the
  test.
- Missing tests for real risks:
  - the probe state machine (generation race in `finish`, the cache filter on client size, no capture while cached);
  - `placement` with `pixels_per_point != 1` and a negative overlay origin (today the origin equals the client origin,
    so the conversion cancels itself out);
  - the PF-2 device-removed path the ticket asked for.
- `window.rs:176-181`: keying by the raw HWND value plus `IsWindow` cannot tell a recycled handle from the old window.
  A recreated viewport with the same value would skip its first full apply. This is rare; clearing the entry when the
  viewport is recreated would close the gap.
- `scoreboard_probe.rs:128-130`: the GlobalScale comes from `game.cfg`. If League writes that file only on exit, a
  HUD change during a game goes unnoticed and the old geometry stays in use [INFERENCE].
- CHANGELOG has entries for the scoreboard and item diff but none for PF-1/PF-2 (CLAUDE.md rule 8).

## Checked and fine

- Read-only boundary: only WGC pixels of the game window (D-55), `GetAsyncKeyState` through the existing hold-key
  poll, and reading `game.cfg`. No input, no memory access, no LCU writes.
- Seams: `scoreboard-geometry` is additive, and serialisation goes by string name, so inserting it into the enum does
  not shift anything. README and `contract.md` rows are added, `names.rs` counts are 19, and the desktop host forwards
  the event to the overlay (`companion-app/src/desktop/host.rs:876`). `replay_runtime_snapshot` replays it after an
  overlay restart.
- Locks: `capture()` takes `scoreboard` and then `hold`. `set_monitored_keys`/`ensure_scoreboard_key` take them one
  after the other (the temporary guard is dropped before the second lock), and `poll_once` returns before `on_key`
  runs. No inverted order, and no lock is held across an await.
- WGC lifecycle in the probe: the held frame, session and pool are closed in `Capture::drop`; `capture` drops before
  `_winrt` (reverse declaration order); the thread exists only per press and only while nothing is cached; the
  generation check discards results that arrive after a game end or key change.
- Detector: O(w·h), strict symmetry, header and top checks, robust bounds and overflow checks, and the 1920-wide
  resample test proves it derives positions from image features.
- Renderer: C.6 anchors (952/1671/1268, tab 1128–1428 × 929–963), number format A.5, `?`/`=`/`≥` cases, the B.3
  outline only on the tab for none/subtle, nothing drawn without geometry or key, the "Always" mode still needs the
  key, not drawn in move mode. The old panel is removed from `MOVABLE`, layout anchors, `Models`, `Retained` and
  `Frozen`, and its nine goldens are deleted.
- PF-1 style healing: `apply_plan` repairs lost TOOLWINDOW/NOACTIVATE/TRANSPARENT/LAYERED bits without moving the
  window, keeps unrelated bits, and drops the cache entry after a failed native call.

---

## Follow-up (2026-12-08, uncommitted tree)

### Verdict: APPROVED (M6 stays an open acceptance item, not a code defect)

PF-2/`augment_capture.rs` reverted → B2/M1 moot.

| Finding | Status | Evidence |
|---|---|---|
| B1 warm-up | Resolved | `scoreboard_probe.rs:285-297` polls `latest()` every 20 ms up to 1 s, re-checking `valid()` (key held, generation, scale, client size) each pass |
| M2 stale geometry | Resolved | `publish` always emits; `geometry: None` flattens to a payload without board fields (`:28-36`, test `:465-478`), overlay `from_value(...).ok()` → `None` (`store.rs` ScoreboardGeometry arm); `on_game_end` resets + publishes (`:95-105`); overlay drops geometry whose `globalScaleMilli` ≠ live HUD scale (`store.rs scoreboard_geometry`) |
| M3 event origin | Resolved | `placement(..., live_origin, ...)` (`item_diff_scoreboard.rs:54-59`), fed from newest live/jungle `gameClientRectPx` (`app.rs` paint call, `store.rs scoreboard_client_rect`); event rect only for the size check |
| M4 unconfirmed cache | Resolved | persisted only when two distinct presses agree within 2 px (`learn`/`agrees` `:48-83`, `finish` `:318-357`); key includes major.minor patch (`cache_key` `:38-46`); held-key/busy presses cannot self-confirm (`press` `:66-74`, test) |
| M5 PF-1 healing | Resolved | `window.rs` `apply_plan` compares `GetWindowRect` + `IsWindowVisible` with the command and re-applies on mismatch; style/layered diffed against live `GWL_EXSTYLE`; failed native calls drop the cache entry |
| Minor: borderless=false | Resolved | `Capture::start_with(..., true)` |
| Minor: game.cfg per tick | Resolved | `on_live` reuses `context["hud"]`; game.cfg only read in the press-time capture |
| Minor: malgun duplicate / doc comment | Resolved | Hangul fallback reused (CHANGELOG PF-1); `league_sans` has its own doc (`theme.rs:512`) |
| Minor: leftovers (i18n anchor, illustration) | Resolved | anchor text "Inside Tab scoreboard"; illustration diff present |
| Minor: recycled HWND | Resolved | dead handles pruned via `IsWindow`; a reused value is healed anyway by rect/visibility/style readback |
| Minor: CHANGELOG PF-1 | Resolved | CHANGELOG line 5 |
| Minor: fixtures untracked | Open | `crates/companion-core/tests/fixtures/scoreboard/` still `??`; `local_occlusion_regressions` still reads `.scratch` (`tests/scoreboard.rs:89-90`). Must be committed with the tests |
| Minor: missing probe/placement tests | Partial | cache-key, confirmation, press-gating, null payload tests added; no `pixels_per_point != 1` placement test, no injected-capture loop test |
| M6 red side | Open | still needs one CHAOS screenshot before SB-2 closes |

### New-defect check

- Cache key/confirmation: no defect. Note: the first unconfirmed detection is published to the overlay (in-memory only) — intended for immediate display, never persisted.
- Null geometry: serde `flatten` of `None` verified by test; overlay requires board fields, so null clears. OK.
- Origin selection: picks newest of live/jungle client rects; both are physical client rects. OK.
- window.rs DPI: eframe/winit run per-monitor-aware, so `GetWindowRect` is physical like the command. If the process were ever DPI-virtualised, rects would mismatch every tick → full apply each second (old behaviour, perf loss only, never wrong). No defect.
- Nit (perf): `scoreboard_client_rect` clones and deserialises two JSON values every frame while item diff is active; cheap but avoidable.
