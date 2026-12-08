# Review: tickets E (overlay process) and B (core side) on top of `d4fb1e8`

Verdict: **APPROVE**. I found no blocker or major defect. The minors below should be fixed or accepted before the gates run. Two of them, M1 (formatting) and M2 (test-module placement), can fail `fmt --check` and clippy `-D warnings`.

Scope: `git diff d4fb1e8` for `crates/companion-overlay/src/{app,store,cli,selftest,bridge_frame,jungle_route,minimap}.rs`, the four test files and the core files from ticket B. I checked them against the full current files and against the pinned eframe 0.37.0, egui-winit 0.37.0 and winit 0.30.13 sources in `~/.cargo/registry`. I did not run any build, test or format step.

## Basis for the repaint analysis (verified in the pinned sources)

- eframe 0.37 skips `App::ui` (and calls only `App::logic`) when `ViewportInfo::visible() == Some(false)` (`eframe-0.37.0/src/native/glow_integration.rs:680-705`). `visible()` is `Some(false)` only if the window is minimized or occluded, and `None` otherwise (`egui-0.37.0/src/data/input/viewport_info.rs:98-104`). `occluded` is set only from `WindowEvent::Occluded`, and winit 0.30.13 never emits that event on Windows (`grep -rl Occluded platform_impl/` lists only ios, x11, macos and web). An overlay hidden with `SW_HIDE` is never minimized. So on Windows `OverlayApp::ui` **does** run while the window is hidden. That confirms the CPU cost described in findings-jungle-lag cause 3, and it means the new gate matters. It also means the EOF wake works while hidden: `check_redraw_requests` paints invisible windows directly (`run.rs:212-235`).
- `OverlayApp` has no `logic()`. If a future winit ever reports occlusion on Windows, `ui()` (and with it the EOF close, `run_jungler` and the jungler snapshot retries) would stop while hidden. This is not a defect today. Moving the host-EOF close into `logic()` would make the shutdown path independent of that behaviour (optional).

## Repaint gating: can the overlay get stuck without painting?

I traced every way the window can become visible. None of them can leave a visible window with no frame scheduled:

| Path | Wake |
|---|---|
| Host `Window(overlay, visible)` | `ShowWindow` queues `WM_PAINT` (native frame). After that, `set_window_visible(true)` calls `ctx.request_repaint()` (`store.rs:1316-1324`). The next frame copies the store, since `touch` raised the revision. From then on, `repaint_after` keeps the 250 ms idle tick. |
| First start | eframe always paints the first frame before showing the window (`epi_integration.rs:441-448`), so `set_repaint_context` is set before any later show. The store starts hidden (`cli.rs:727`), and the window really is hidden at that point. |
| Message arrives while the HWND is missing | The store is not changed. The 200 ms retry tick applies the message and sets the store through the same path. |
| Loadscreen shown while the overlay is hidden | Deferred callback → `request_repaint_of(ROOT)` (`panels/loadscreen.rs:288`), plus `request_event_repaint` (`cli.rs:683`). Every event repaints while `loadscreen_shown` is set (`cli.rs:917-919`). |
| Move mode | Shown only through the host's `Window` message (no other `ShowWindow` exists in the crate), so it is the same path as the first row. |
| Preview / self-test | No shared store. `OverlayState::new()` keeps `window_visible: true`, so behaviour is unchanged. |
| Host EOF / pipe loss | `note_host_eof` wakes the loop (`store.rs:1347-1352`). The frame then closes the window, hidden or not (see above). There is no reconnect: the host starts a new process, and its job object kills an orphan. |
| Hidden → visible race | `request_repaint` is sticky inside egui. A request made during a running pass schedules another pass, so no wake-up is lost. Calling it under the shared lock cannot deadlock: the UI thread never takes the store lock while holding egui's context lock. |

While the window is visible, the cadence is unchanged. The pulse (`PULSE_FRAME`), the ring (`RING_FRAME`), the gate expiries, `jungler_wake` and the 250 ms idle tick are all requested exactly as before when `self.state.window_visible()` is true (`app.rs:672-674`, `1476-1483`). Events now also repaint right away while visible. That makes hold keys and timers more responsive and paints the same pixels.

Speech: `consider_callout` runs only from `apply` (jungle-tracker event) and `commit_jungler_snapshot` on the pipe thread (`store.rs:619-624`, `809-818`), never from painting. It still fires while hidden.

## Findings

### Blocker
None.

### Major
None.

### Minor

**M1. The formatting gate will fail.** At `cli.rs:72-85`, `90-91`, `106-107`, `683`, `869-877` (`},` after a block), `store.rs:811-814` (a needless reformat of the `hydrated` call), `store.rs:1334-1335`, `selftest.rs:113`, `550` and `955`, and the long lines in `store.rs:1529-1561`, the code is not rustfmt output.
- Effect: `cargo fmt --all -- --check` and the `windows` and `linux-core` CI jobs go red.
- Fix: run `cargo fmt --all`. The orchestrator planned to do this.

**M2. Test modules sit in the middle of their files.** `cli.rs:65` (`mod diagnostic_tests` before all items), `store.rs:1523` (`snapshot_tests` before `millis` and the rest) and the start of `app.rs:1940`.
- Effect: clippy `items_after_test_module` (style, so a warning, which `-D warnings` turns into an error) may fire. [INFERENCE] I am not sure whether the lint still requires the module to be named `tests`, so I have not shown that it fires.
- Fix: move each `#[cfg(test)] mod` to the end of its file. That is the crate's convention anyway.

**M3. The order of "store learns" and "window shown" was reversed, and the comment is now wrong.** `apply_live_window` (`cli.rs:671-692`) calls `window::apply` first and only then sets `set_window_visible` or `set_loadscreen_shown`. Before this change the store was updated first. The comment at `cli.rs:974-976` still says "the store learns that first, so the frame after the show paints it".
- Effect: the `WM_PAINT` caused by `ShowWindow` can run one frame on the old store (panels gated hidden, loadscreen still deferred and empty). The explicit repaint fixes it in the next frame. The cost is one empty or late frame, about 16 ms, and the overlay is not stuck.
- Fix: inside `apply_live_window`, update the store (under the lock) before `window::apply`, then log once the apply has happened. The simpler alternative is to keep the order and correct the comment.

**M4. Hidden-time work that `ui()` used to drive every 250 ms now stops while hidden.**
- What stops: jungler timers (`run_jungler`, `app.rs:1186-1193`), including the `Retry` timer that re-arms the tracker's snapshot request (`jungler_page.rs:1429-1431` → `connect()`), and the minimap expiry publish `bridge_frame::on_frame` (`app.rs:616`).
- Effect: if the first snapshot request fails while the overlay is hidden (lobby or loading phase), hydration waits until the next show. The card is invisible meanwhile, and events are accepted without hydration (`jungler_page.rs:1178-1188`), so speech is unaffected. The native renderer expires minimap frames on its own clock (`native_overlay_bridge.rs:8-13`), so a delayed expiry publish is harmless.
- Fix: none required. If the retry should keep running, the pipe thread could ask for one wake at `jungler_wake` even while hidden: one frame per retry, not 30 Hz.

**M5. Copy-on-write now clones the controllers on every live tick.** `observe_jungle_route` runs on every `live` event and always calls `Arc::make_mut(&mut self.jungle_route)` (`store.rs:1000`), even when nothing changes. The UI copy shares that `Arc` after every frame copy, so each live tick now deep-clones `RouteController`, which used to be mutated in place. The same happens for `augments` and `loadscreen` on their events.
- Effect: about 1 Hz and probably small. [INFERENCE] I did not measure the size of the route data.
- Fix: none required. Optionally, have `observe` decide on `&self` first and only `make_mut` when it changes something.

**M6. Fade frames still deep-copy some state.** A fade frame still clones `JunglerPage`, which holds several `serde_json::Value`s: the tracker snapshot with its probability cells, plus `frame`, `strip` and `jungler` (`jungler_page.rs:391`, `438`, `731-732`, `848`). It also still clones `PrefStore` and `BridgePublisher`. The big tree, `live.raw`, is now shared, which was the acceptance criterion.
- Effect: remaining CPU per fade frame, a few KB. [INFERENCE] The size is estimated, not measured.
- Fix: none required for this ticket. If cause 3 is measured again, put the held snapshot `Value` in `JunglerPage` behind an `Arc` the same way.

**M7. A broken stderr pipe can panic the pipe thread.** `eprintln!` panics if the write fails with anything other than `ERROR_INVALID_HANDLE`. When the host is gone, the pipe's read end is closed, the write fails with `ERROR_NO_DATA` or `ERROR_BROKEN_PIPE`, and the panic hits the pipe thread at `cli.rs:1008` or `781`/`795`.
- Effect: the panic happens after `note_host_eof`, and the default unwind strategy only ends that thread. The host job object kills the process anyway. Practically harmless.
- What does not panic: a GUI-subsystem exe started by hand with `overlay --pipe` has a null stderr handle. std maps that to `ERROR_INVALID_HANDLE` and treats the write as success, so there is no panic; the lines are silently dropped.
- Fix (optional, small): write the four records with `let _ = writeln!(std::io::stderr().lock(), …)`.

**M8. The diagnostic contract has small inaccuracies.**
- `pipe state=reconnecting` is logged before the one and only connect attempt (`cli.rs:769`). It means "connecting". The ticket prescribed the word, so keep it, but the comment should say so.
- The selftest `focus.reason` says `helper_not_foreground` for every skip, including a missing helper or overlay HWND (`selftest.rs:540-542`, `955`). Use a distinct reason such as `no_window`.
- The `start` line also prints in preview and self-test runs, with `host_pid=0`. That is fine, but the record does not say which mode ran.

**M9. `focus.kept_on_show` has side effects and a coverage gap.**
- Exit code: it cannot fail spuriously on CI. A refused `SetForegroundWindow` (background process, or no interactive foreground) produces `None`, which `unwrap_or(true)` keeps green (`selftest.rs:224`). `focus_attempted` is set on every path that reaches `step_second_viewport`, which both renderers reach.
- Side effects: on the measured path the helper keeps the foreground and is then destroyed (`selftest.rs:528-533`), so Windows hands the foreground to some other window, not the one the user had before. The helper's own `SW_SHOW` at creation already did the same, so this is not new. On the skip path the overlay is left hidden. The very next phase (`WindowHide`) hides it anyway, so no later check is affected.
- Coverage: the check only re-confirms `SW_SHOWNOACTIVATE` and `SWP_NOACTIVATE` in `window::apply`. The other show of the root window, eframe's first-frame `window.set_visible(true)` (`epi_integration.rs:448`, relying on `with_active(false)`), is not measured. U3 is still unexplained.
- Fix (optional): save `GetForegroundWindow()` before the probe and restore it afterwards. To close the gap, add a second probe that measures the foreground across the first frame.

**M10. The tests do not cover the decisions that matter.**
- `app.rs:1941-1960` tests `periodic_repaint` (`visible.then_some`) and a 4-step fold over `visibility_repaint` (`!was && now`). Both are close to tautologies over one-liners. Only the `repaint_after(..) == MAX` assertion exercises real code.
- Untested: (a) `set_window_visible(false→true)` asks the stored context for a repaint, while `true→true` and `→false` do not; (b) `note_host_eof` asks the context for a repaint; (c) a hidden `OverlayApp` frame with a danger card or a running fade requests no repaint, while the visible one still requests `PULSE_FRAME`; (d) for B, a settings export → import round trip that keeps `overlayRenderer_v1` (backend `storage.rs` tests).
- Suggestion: (a) and (b) are short with a headless `egui::Context::default()`, `set_repaint_context`, then `ctx.has_requested_repaint()`. For (c), use the kittest harness with a hidden state and assert that the harness reports no pending repaint.
- `store.rs:1523-1562`: this test depends on the fade being due at 3505 ms with the fixture's wall-clock settings. It has never run. [INFERENCE] It is a possible first-run failure, not shown to fail.

## Ticket B (core side)

- No references remain in code to `NativeSwitch`, `native_text`, `overlay_cards::native`, `settings.overlay.native*` or `overlay-renderer-native`. I ran `rg` over the repo, excluding `target`, `.scratch`, `*.md` and `dist*`. `OVERLAY_RENDERER_V1` stays in `keys::KEYS`, so the 55-key contract (`prefs.rs:122-140`, `tests/prefs.rs:185`, `228`) is consistent.
- Load, export and import are unaffected. `PrefStore::with_snapshot` keeps any value (new test `tests/prefs.rs:240-250`). Export and import in `companion-backend/src/storage.rs:550-600` have no key allowlist, so a stored `"webview"`, `"native"` or garbage value passes through unchanged. The only remaining reader of the key is the app SSR test `companion-app/tests/overlay_ssr.rs:627`, which is outside this scope.
- The JS-golden text test (`tests/overlay_cards.rs:1634-1640`) now compares the plain globals text. Before, it removed the native row before comparing, so the golden was always the version without the row.
- No raw keys appear in markup from the core side: the three removed keys existed only in `extra_text`, not in `i18n.json`. The app-side switch is owned by the other half of ticket B.

## Not verified
- Compile, clippy, fmt and all tests (none were run).
- Clippy behaviour in M2.
- Sizes in M5 and M6.
- Whether the snapshot test in M10 passes on its first run.
