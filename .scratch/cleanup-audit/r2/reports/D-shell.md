# D-shell — shell-window layer simplification

## Analysis

### What was verified

#### The three `impl Host` and what each returns for the window accessors

Grep for `impl Host for` over `crates/` finds exactly three backend-`Host`
implementations (the app's `ProfileHost`/`OverlayHost` traits are unrelated):

| Host | `shell_loadscreen_window` | `shell_overlay_window` | `probe_loading_target` today | `primary_monitor` today |
|---|---|---|---|---|
| `DesktopHost` (production) — `crates/companion-app/src/desktop/host.rs:106`, accessors `:111`/`:115` | `&NO_WINDOW` (`NoShellWindow`, `:185`) | `&NO_WINDOW` | Real Win32 probe, but hidden inside `NoShellWindow`'s `LoadscreenWindow` impl (`desktop/host.rs:221-242`): maps `companion_win::win_overlay::probe_loading_target` (`companion-win/src/win_overlay.rs:176`) into backend `LoadingTarget`/`RectPx` (`host_rect` at `desktop/host.rs:181`-ish) | `NoShellWindow` returns `None` (`:215`); the switch then falls back to the native window |
| `HeadlessHost` (in-process backend without a shell) — `crates/companion-backend/src/inproc.rs:168`, accessors `:173`/`:177`, field `window: NoWindow` (`:165`, constructed `:261`) | `&self.window` (`NoWindow`, `inproc.rs:98`) | `&self.window` | Stub: `Unknown` (`inproc.rs:129`) | Stub: `None` (`inproc.rs:123`); switch falls back to native when active |
| `FakeHost` (tests only) — `crates/companion-backend/src/host.rs:656` (in `#[cfg(test)] mod fake`), accessors `:660`/`:663` | `&self.window` (`FakeWindow`, `host.rs:494`) | `&self.overlay` (`FakeOverlay`, `host.rs:570`) | `FakeWindow::probe_loading_target` logs `"probe_loading_target"` and returns `Unknown` (`host.rs:495`) | `FakeOverlay::primary_monitor` logs `"primary_monitor"` and returns the configured `primary` (`host.rs:624`) |

`InProcBackend::headless` (`inproc.rs:257`) is the only constructor of
`HeadlessHost` and is used by tests/`startup.rs:356`; the wasm web backend
(`companion-app/src/backend_web.rs`) implements no `Host` at all (JS mock).

#### Every type of the layer

- Traits: `Host` (`host.rs:87`-ish; window accessors at `:96`/`:100`),
  `LoadscreenWindow` (`host.rs:69` `probe_loading_target` plus
  exists/position/size/visibility/setters/show/hide/reassert_*),
  `OverlayWindows` (`overlay_windows.rs:27`-ish; `primary_monitor` at `:56`).
- Real windows/state: `NativeWindow` + `NativeWindows` + `WindowState` +
  `shell_state` (`overlay_windows.rs:114`) + `ChildWindows` resolution.
  `NativeWindow` implements `OverlayWindows` only (`overlay_windows.rs:216`);
  it has no `LoadscreenWindow` impl (no probe, `show` is infallible there).
- Switches: `OverlaySwitch` (`overlay_windows.rs:500` impl, struct `:486`)
  and `LoadscreenSwitch` (`:549`/`:554`), both built only in
  `Handle::overlay_windows` (`host.rs:218`) and `Handle::loadscreen_window`
  (`host.rs:234`), with `native = is_active().then_some(...)`.
- No-op windows: `NoShellWindow`/`NO_WINDOW` (`desktop/host.rs:185-242`) and
  `NoWindow` (`inproc.rs:98-158`). Both: `exists()=false`, all reads `None`,
  all setters/show/hide/reassert no-ops, `hwnd=None`, `primary_monitor=None`,
  loadscreen `show()=Ok(())`. The single exception is `NoShellWindow`'s real
  probe above; `NoWindow`'s probe is `Unknown`.
- Test doubles: `FakeWindow` (loadscreen, `host.rs:494`) and `FakeOverlay`
  (overlay, `host.rs:570`, stateful `WindowState` + call log + `hwnd` 1/2).

#### Switch methods: callers, native behaviour, no-op behaviour

`OverlaySwitch` (`overlay_windows.rs:500-545`) delegates every method to
`active()` = native overlay window if present, else shell — **except**
`primary_monitor` (`:540`), which is `shell.or(native)`. Callers of
`Handle::overlay_windows()`/`overlay_window()` (`host.rs:227` exists-check):
`overlay_window.rs` (`log_visibility` exists `:217`; `place_and_show_overlay`
via `target_monitor_bounds` `:255` primary-monitor fallback, set/show;
`hide_overlay`, `assert_overlay_on_top` is_visible/reassert,
`set_overlay_interactive`), `companion-win/win_overlay.rs`
(`on_league_foreground` `:363` exists/is_visible/reassert/hide;
`reassert_hardening` early-returns when native active `:296`, else
`hwnd`-based hardening `hwnd_of` `:243`;
`check_exclusive_fullscreen` reads `hwnd` for z-order), `startup.rs:294`
exit hide. `set_interactive` is the trait default (focusable + ignore
negated) on both `NativeWindow` and the no-ops; via the switch it routes to
`active()`.

`LoadscreenSwitch` (`overlay_windows.rs:554-640`): `probe_loading_target`
always goes to the shell (`:555`, comment: the probe looks for the *game's*
window); `reassert_hardening` goes to the shell only when native is absent
(native branch: nothing, the child re-hardens per message); every other
method goes to the native loadscreen window when present (reads come from
its watch `state()`), else the shell; native `show` maps to `Ok(())`.
Callers: `loadscreen_manager.rs` (probe `:1317`/`:1599`/`:1622`/`:1663`;
`show_at_bounds` `:1683` exists/outer_position/inner_size/is_visible/setters/
show/reassert_topmost/reassert_hardening; `hide_loadscreen` `:1720`;
trailing `reassert_hardening` in `sync_window` `:1679`) and `startup.rs:295`.

Native (`NativeWindow`, `overlay_windows.rs:216-302`): `exists()` always
`true`; reads return `Some(state…)` from the watch channel; setters apply via
`update` = `send_if_modified` (a message is sent only on change);
`reassert_topmost` = `send_modify` (unconditional resend);
`hwnd` resolves the child's real HWND by pid+exact title with a 500 ms miss
throttle (`ChildWindows::resolve`); `primary_monitor` is the Win32 primary
monitor (`native_window::primary_monitor`, `overlay_windows.rs:361`;
`None` off Windows). No-op shell windows answer `false`/`None` and discard
every call — which is precisely what makes pre-activation calls vanish in
production (see start sequence).

#### The window-message sequence (the contract that must not change)

Messages are `Message::Window { target, visible, rect, interactive }` with
`interactive = focusable && !ignore_cursor_events`
(`WindowState::message`/`interactive`, `overlay_windows.rs:60`-ish), produced
only by `NativeWindows::messages()` — the pipe format is untouched by this change.

1. **Start.** `DesktopHost::boot` (`desktop/host.rs:54`-ish) builds the
   backend, runs `startup::start`, installs the foreground hook, then
   `overlay::start` spawns the supervisor. `run_child` spawns
   `lol-companion.exe overlay --pipe --host-pid <pid>`, then calls
   `handle.activate_native_windows()` (`desktop/host.rs:717`) — queued as a
   main-thread job. `switch_to_native_windows` (`host.rs:254`):
   `shell_window_state` (`host.rs:169`) returns `None` for both windows
   because production shells have `exists()=false` (the read closures are
   not even called); `activate_with(None, None)` (`overlay_windows.rs:437`)
   sends nothing and just flips `active`; the two shell `hide()` calls are
   no-ops. **Any window call queued before this job runs goes to the no-op
   shell and is discarded** — the turn order (`run_in_turn`, `host.rs:123`)
   serialises jobs, so calls queued after activation drive the native
   windows. After the pipe handshake, `set_child(pid, titles)` and
   `native_windows.messages()` (`desktop/host.rs:742`).
2. **Initial state of the first messages.** `messages()` subscribes both
   watch channels and marks both changed, so a session starts with the
   current state of both windows. In production that is the defaults from
   `NativeWindows::default`: overlay hidden at (0,0) 1920×1080,
   loadscreen hidden at (0,0) 800×600, both `visible=false`,
   `interactive=false`. The owned test
   `a_changed_window_goes_out_once_and_a_topmost_reassert_goes_out_again`
   pins exactly this pair (overlay first, then loadscreen), and
   `window_changes_reach_the_overlay_process_over_a_session` pins the same
   order over the real pipe. Changes made between activation and the
   `messages()` subscription collapse into this first pair (watch latest).
3. **During a session.** Each state-changing update sends one `Window`
   message; unchanged updates send nothing; `reassert_topmost` resends the
   current state. `set_interactive` performs two updates (focusable,
   ignore) which the session may coalesce to the final flag.
4. **Gameflow / live transitions** do not send window messages themselves
   (`startup.rs` sink only resets the relic tracker on terminal phases).
   They act through queued jobs: live-client first-valid-clock →
   `show_overlay` if foreground (`live_client.rs:165`); each poll
   `reassert_and_check` else `assert_overlay_on_top`; endpoint gone after
   `in_game` → `hide_overlay` (`live_client.rs:335`). The foreground hook
   places/shows on the League monitor (primary-monitor fallback) and hides
   on background unless move/preview. `show_overlay`/`hide_overlay`/
   `set_overlay_interactive` (`overlay_window.rs:286`/`:318`/`:349`) decide
   from state, then call `overlay_window()` — `Some` only when the window
   `exists()`.
5. **Move mode** (`shell_commands.rs:44`): on = `show_overlay` +
   `set_overlay_interactive` + `MoveMode` event; off =
   `set_overlay_interactive` + event + conditional `hide_overlay`.
6. **Loadscreen enter/leave.** `sync_window` (`loadscreen_manager.rs:1614`)
   probes, decides presentation, and either `show_at_bounds` (`:1683`:
   error if `!exists`, set_position/set_size when changed,
   set_ignore(true) when changed-or-shown, show, reassert_topmost,
   reassert_hardening) or `hide_loadscreen` (`:1720`: hide when known
   visible). Leave paths (`finish_matching` `:144`, phase/process/opt-out)
   end in `sync_window` → hide. Pulses re-probe and reassert. Probing and
   hardening produce no messages themselves (hardening is a no-op while
   native is active), but the probe result steers bounds/visibility.

#### Tests pinning the layer

- Owned (`overlay_windows.rs` tests): the webview-order test, the
  native-takes-every-call test, the anchor-mirror equivalence test, the
  changed-window/resend test (initial pair), the loadscreen-switch test,
  the handles/primary-monitor test, the over-the-pipe session test, both
  handover tests (`switching_to_the_native_renderer_hands_over_the_windows_as_they_are`,
  `a_switch_during_move_mode_hands_over_an_interactive_overlay`), plus
  child-handle resolution tests. The `shell()`/`shell_with()` helpers build
  a `FakeHost` with `FakeOverlay.primary = Some(PRIMARY)` and the League
  monitor set.
- `host.rs` tests use `fake::handle(FakeWindow::default())` (event/replay
  assertions) and one `InProcBackend::headless` turn-order test.
- `loadscreen_manager.rs` `window_tests` (**not an owned file**) construct
  `FakeWindow { missing/position/size/visible }` via `fake::handle` and
  assert the inactive-shell call order of `show_at_bounds`/`hide_loadscreen`.
  They compile against `Handle::loadscreen_window()` returning
  `Box<dyn LoadscreenWindow>` and against the `FakeWindow` field shape.
- App tests: `overlay_chains.rs`'s `FakeHost` implements the app-side
  `OverlayHost` trait, not backend `Host`; `desktop_shell.rs` pins overlay
  process backoff/window size only. Neither constructs backend no-op types.

### Step list, with the per-step equivalence proof

- **S1 — pull `probe_loading_target` into `Host`; `LoadscreenSwitch` probes
  the host, not the shell window.** Safe. Production: the Win32 mapping moves
  verbatim from `NoShellWindow` (`desktop/host.rs:221`) to
  `DesktopHost::probe_loading_target` — same enum translation, same
  `host_rect`. Headless: `Unknown`, identical to `NoWindow`. Fake:
  `FakeHost` logs the same `"probe_loading_target"` into the same shared log
  ( `FakeHost::new` clones `FakeWindow`'s log) and returns `Unknown`,
  identical to `FakeWindow`. `Handle::loadscreen_window()` keeps its
  signature, so `loadscreen_manager.rs` is untouched. Probes emit no window
  messages; identical probe results steer identical sync decisions.
- **S2 — pull `primary_monitor` into `Host`; `OverlaySwitch` asks the host.**
  Safe. Desktop/Headless hosts replicate the old switch formula
  `shell(None).or(native-if-active)` exactly: gated on `is_active()`, value
  from `NativeWindow`'s own Win32 primary-monitor impl on
  `parts.backend().native_windows.overlay`. `FakeHost` replicates its old
  formula exactly too: `FakeOverlay::primary_monitor()` (same log line,
  same configured value) `.or(native-if-active)`. `Handle::overlay_windows()`
  keeps its signature, so `overlay_window.rs`/`win_overlay.rs` (the
  `target_monitor_bounds` fallback at `overlay_window.rs:255`) are
  untouched. A monitor read emits no message; placement coordinates are
  identical per host.
- **S3 — replace the switches by `Option<&NativeWindow>` in the `Handle`
  accessors: BLOCKED, not attempted.** The accessors' current signatures
  (`Box<dyn OverlayWindows>`, `Option<Box<dyn …>>`, `Box<dyn LoadscreenWindow>`)
  are used by non-owned `overlay_window.rs`, `loadscreen_manager.rs`,
  `startup.rs` and `companion-win/win_overlay.rs`, and
  `loadscreen_manager`'s tests construct `FakeWindow` through the fake
  handle. Changing them requires editing those files — per the ticket that
  step stops here and is reported under "Needs the orchestrator". The
  inactive semantics also cannot be preserved by returning the native
  window unconditionally: pre-activation calls must be discarded (start
  sequence, point 1) so the first messages stay the hidden defaults.
- **S4 — remove the handover (`shell_window_state`/`shell_state` reads +
  shell hides in `switch_to_native_windows`, `activate_with`): BLOCKED, not
  attempted.** In production both states are provably `None` and both hides
  no-ops, but the owned handover tests pin the messages and hide order for a
  shell window that exists; deleting that code means deleting those
  assertions, which the ticket forbids ("never drop an assertion about a
  message or a state"). It belongs with S3's sweep.
- **S5 — delete `NoShellWindow`/`NoWindow`: BLOCKED** (they are the inactive
  delegation target until S3 lands). After S1/S2 they no longer carry the
  probe/monitor logic in production; what remains in them is the discard
  behaviour listed above.

Note on the ticket's guard for S1/S2 ("only if they are the last users"):
while the native window is active, the shell windows are used *only* for
probe and primary-monitor — they are the last users of the shell abstraction
in the active branch, and moving them is the audit's stated first step.
They are not the last users overall (the inactive branch still delegates to
the shell windows), which is exactly why S3–S5 remain blocked above.

## Done

Implemented S1 and S2 only (the provably safe steps); S3–S5 stopped at the
ownership boundary, see "Needs the orchestrator". No window message, log
line or state transition changed: `NativeWindows`, `messages()`,
`activate_with`, the switches' delegation order and every `Handle`
accessor signature are untouched.

- `crates/companion-backend/src/host.rs`
  - `Host` trait gained `probe_loading_target(previous)` and
    `primary_monitor()` (with docs: machine/host properties, not window
    calls). The `shell_*_window` docs no longer claim a webview renderer;
    they state the shell window is acted on while the native windows are
    not handed over yet, and that the probe does not go through it.
  - `Handle::overlay_windows()` / `Handle::loadscreen_window()` now also
    pass `host: &*self.host` to the switches; their docs updated likewise.
  - `fake::FakeHost` implements both new methods with the old formulas:
    probe logs `"probe_loading_target"` (same shared log) and returns
    `Unknown`; monitor is `FakeOverlay::primary_monitor()` (same log line
    and value) falling back to the native window while active.
- `crates/companion-backend/src/overlay_windows.rs`
  - `OverlaySwitch` and `LoadscreenSwitch` gained a `host: &'a dyn Host`
    field. `OverlaySwitch::primary_monitor` now delegates to
    `host.primary_monitor()` (was `shell.or(native)`);
    `LoadscreenSwitch::probe_loading_target` now delegates to
    `host.probe_loading_target(previous)` (was shell). Switch/struct docs
    updated from "webview renderer" / "stays with the shell" wording.
- `crates/companion-backend/src/inproc.rs`
  - `HeadlessHost` implements `probe_loading_target` (`Unknown`, as
    `NoWindow` did) and `primary_monitor` gated on
    `native_windows.is_active()` (replicating `shell(None).or(native)`).
    `NoWindow` itself is unchanged (still the inactive discard target).
- `crates/companion-app/src/desktop/host.rs`
  - `DesktopHost` implements `probe_loading_target` — the Win32 mapping
    moved verbatim from `NoShellWindow` (same `companion_win` call, same
    `host_rect` translation) — and `primary_monitor` with the same
    active-gated native fallback as the headless host.
  - `NoShellWindow`'s `LoadscreenWindow::probe_loading_target` is now a
    stub returning `Unknown`, like its other methods; the real probe no
    longer lives on a no-op window type. `NO_WINDOW`/`NoShellWindow`
    otherwise unchanged.

Checks run (only the ticket's allowed commands, `CARGO_TERM_COLOR=never`,
`-j 6`): compiled with clippy after the S1+S2 step
(`cargo clippy -p companion-backend -p companion-win --all-targets
--all-features -- -D warnings` and, in `crates/companion-app`,
`cargo clippy --lib --bins -- -D warnings` — both clean), then
`cargo fmt -p companion-backend` and app `cargo fmt`, then final gates:
backend+win clippy `--all-targets` clean (exit 0), app clippy
`--all-targets` clean (exit 0), `cargo test -p companion-backend
-p companion-win` all suites ok (772 lib tests passed, 0 failed),
app `cargo test` all suites ok (482 lib tests passed, 0 failed).

## Deleted tests

None. No assertion about a message, state or call order was dropped; the
handover and webview-leg tests remain because S4 was not taken (see
"Needs the orchestrator").

## New or changed tests

- New: `the_headless_host_probes_no_game_window_and_no_primary_monitor`
  (`inproc.rs` tests) — pins the headless host's new `Host` answers:
  probe `Unknown`, primary monitor `None` while inactive (the values the
  switches used to read from `NoWindow`).
- Renamed, assertions unchanged (`overlay_windows.rs` tests):
  `the_loading_screen_follows_the_switch_and_the_probe_stays_with_the_shell`
  → `the_loading_screen_follows_the_switch_and_the_probe_stays_with_the_host`;
  `only_the_shell_windows_have_handles_and_the_monitor_comes_from_the_shell`
  → `only_the_shell_windows_have_handles_and_the_monitor_comes_from_the_host`.
- Every other pinning test is unchanged and passing, in particular the
  initial-message pair (`a_changed_window_goes_out_once_and_a_topmost_reassert_goes_out_again`),
  the over-the-pipe session test, both handover tests, the anchor-mirror
  equivalence test, and `loadscreen_manager`'s non-owned `window_tests`
  (which compile and pass against the unchanged `loadscreen_window()`
  signature and the unchanged `FakeWindow` shape).

## Needs the orchestrator

Remaining steps of the audit recommendation, blocked on non-owned files
(per ticket: stop the step and report):

1. **S3 — replace the switches by `Option<&NativeWindow>`** in
   `Handle::overlay_windows()` / `overlay_window()` /
   `loadscreen_window()`. Requires signature changes in non-owned
   `crates/companion-backend/src/overlay_window.rs` (exists/primary-monitor
   placement logic), `loadscreen_manager.rs` (`show_at_bounds` exists/show
   handling; `NativeWindow::show` is infallible vs the trait's
   `Result`), `startup.rs` (`hide_overlays_for_exit`), and
   `crates/companion-win/src/win_overlay.rs` (foreground hook,
   hardening/hwnd probes), plus adapting `loadscreen_manager`'s
   `window_tests`, which construct `FakeWindow` through the fake handle.
   The replacement must preserve inactive semantics exactly: `None` means
   "no window, discard calls" (`exists()=false` today), never the native
   window early — otherwise pre-activation calls would mutate state and
   change the first window messages (hidden defaults).
2. **S4/S5 — delete the shell-window handover and the no-op types.**
   Once S3 lands: remove `shell_window_state`/`shell_state` reads and the
   shell `hide()` calls in `switch_to_native_windows`, `activate_with`,
   the `shell_*_window` accessors from `Host`, `probe_loading_target` from
   `LoadscreenWindow` and `primary_monitor` from `OverlayWindows`, the
   `NoShellWindow`/`NO_WINDOW` (app) and `NoWindow` (backend) types, and
   adapt the handover/webview-leg tests in `overlay_windows.rs` (they
   currently pin behaviour that only exists for the fake shell windows).
   Production equivalence for this deletion was verified in the analysis
   (both production shells always `exists()=false`), but the test
   assertions must be re-pointed, not dropped.
3. **Parent gates:** run the full project gates beyond this ticket's
   allowed subset (`npm run verify` / `scripts/gates.sh rust` per
   `CLAUDE.md`) before committing, and decide on the `CHANGELOG.md`
   entry (internal refactor, no behaviour change). Also runtime-smoke the
   desktop build once: overlay appears in game, loadscreen appears in a
   custom/practice game (the moved Win32 probe has no unit coverage for
   the desktop host itself; see Risks).

## Risks

- **Monitor fallback formula:** `DesktopHost`/`HeadlessHost::primary_monitor`
  replicate the old switch formula (`shell` was `None`, then native only
  while active) by gating on `is_active()`. Verified by code reading and
  by the unchanged placement tests; a future host author must notice the
  gate if they implement the new trait method (compile-enforced, but the
  semantics are per-host by design).
- **Probe path coverage:** the verbatim-moved Win32 probe on `DesktopHost`
  is compiled and clippy/test-clean, and `companion-win`'s probe unit
  tests pass, but no automated test exercises `DesktopHost`'s mapping
  against live windows (same gap as before — the probe previously hid
  inside `NoShellWindow`). The orchestrator's runtime smoke (above)
  should cover loadscreen placement in a real custom game.
- **Initial message state:** untouched by construction (`NativeWindows`
  defaults, `messages()`, activation order and the discard-before-activation
  behaviour are all unchanged) and pinned by passing tests
  (`a_changed_window_goes_out_once_and_a_topmost_reassert_goes_out_again`,
  `window_changes_reach_the_overlay_process_over_a_session`).
- **Remaining indirection:** the switches and both no-op types still exist
  for the inactive branch until the orchestrator lands S3; this change
  removes their probe/monitor responsibilities only. The stale
  `FakeWindow::probe_loading_target` / `NoWindow` / `NoShellWindow` stub
  implementations remain trait-required and unreachable through `Handle`
  for the probe (FakeOverlay's monitor is still used, via `FakeHost`).
