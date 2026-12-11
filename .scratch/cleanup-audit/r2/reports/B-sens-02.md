# B-sens-02 report

Owned paths edited: `crates/companion-backend/src/hold_keys.rs`,
`crates/companion-backend/src/game_config.rs`,
`crates/companion-win/src/win_overlay.rs`, `crates/companion-win/src/lib.rs`.
No other file was edited. Output files: `verdicts/B-sens-02.tsv` (88 lines,
numbers 1–88 each once, verified with `wc -l`/`diff` against `seq 1 88`),
this report.

Verdict counts: DONE 8 · ALREADY 1 · CROSS 15 · RULE 12 · DUP 52 · FALSE 0 ·
BUG 0 · NOCHANGE 0.

## Done

- **#5 (also #4, #6, #38) — visibility in `hold_keys.rs` and `game_config.rs`.**
  `key_name_to_vk`, `set_monitored_keys`, `spawn_poll`: `pub` → `pub(crate)`;
  `key_edges`, `poll_interval_ms`: `pub` → `fn`. `find_lol_config_path`,
  `restore_original_config`: `pub` → `pub(crate)`.
  Proof of zero external users (repo-wide grep `src`+`tests` of all six crates):
  `key_name_to_vk` only in `hold_keys.rs` itself and
  `companion-backend/src/scoreboard_probe.rs` (same crate);
  `key_edges`/`poll_interval_ms` only inside `hold_keys.rs` (poll pass + child
  tests); `set_monitored_keys` only in `companion-backend/src/inproc.rs`
  (same crate; the preview/app hits are the IPC command name string, not this
  function); `spawn_poll` only in `companion-backend/src/startup.rs`;
  `find_lol_config_path`/`restore_original_config` only in
  `companion-backend/src/shell_commands.rs` and `game_config.rs` itself.
  Deliberately NOT narrowed: `set_borderless_windowed` (never-touch rule for
  that symbol), `parse_game_config` and `cached_lol_config_path` (used
  cross-crate by `companion-win/src/win_overlay.rs`), `GameConfig` fields
  (read cross-crate / crate-wide).

- **#8 (also #9–#13) — dead `GameConfig.width`/`height` and serde derives in
  `game_config.rs`.** Removed both fields, the `Width`/`Height` parser arms and
  locals, the struct literal entries, `Serialize`/`Deserialize` from the derive
  and the `use serde::{...}` import (derive is now `Debug, Clone`).
  Proof: grep `config.(width|height)` across `companion-backend/src`,
  `companion-win/src`, `companion-app/src` hit only the three test assertions
  at audit lines 546/547/700 in `game_config.rs`; production readers are
  `config.window_mode` (shell_commands, win_overlay), `flip_minimap` /
  `*_scale_milli` (host `minimap_hud`, scoreboard_probe). Grep for serde use of
  `GameConfig` repo-wide: none. The three assertions pinning the dead fields
  were removed; the surrounding tests (`test_parse_config`,
  `test_parse_config_with_comments`) keep their `window_mode` assertions.
  `test_parse_config_only_width` is unchanged and still valid: a lone `Width=`
  line is now ignored like any unknown key and still yields
  `MissingWindowMode`. The ini example in the struct doc (a `game.cfg` format
  illustration, still accurate as a file format) was kept.

- **#17 (also #19, #20, #21) — HUD scale parsing dedup in `game_config.rs`.**
  New private `fn scale_milli(value: &str) -> Option<u32>` directly above
  `parse_config_contents`; the `MinimapScale` and `GlobalScale` arms both call
  it. Identical-behavior proof: the extracted chain is copied byte-identical
  from both arms (`parse::<f32>().ok()`, `.filter(|v| v.is_finite() && *v > 0.0
  && *v <= 4.0)`, `.map(|v| (v * 1000.0).round() as u32)`); no rounding,
  limit, or error-path change.

- **#22 (also #23; lock_cache part of #25) — test helper `lock_cache()` in
  `game_config.rs`** now delegates to `CACHE_LOCK.lock_recover()`. Identical
  semantics: `LockExt for Mutex` (`lock_ext.rs:21`) is exactly
  `.lock().unwrap_or_else(|poisoned| poisoned.into_inner())`; `LockExt` is
  already imported at the top of `game_config.rs` and used by non-test code in
  the same file.

- **#24 — `backup_path` helper used in tests (`game_config.rs`).** Four test
  sites now call `backup_path(&path)` instead of
  `path.with_extension("cfg.backup")`. The helper body is unchanged
  (`config_path.with_extension("cfg.backup")`), so results are identical.
  Post-edit grep `cfg.backup|backup_path` in the file confirms the definition
  is intact and the only remaining literal is the expected filename list
  assertion (`"game.cfg.backup"`), which is correct as-is.

- **#49 (also #50; win_overlay part of #48) — false tao/Tauri comments in
  `win_overlay.rs`.** Rewrote the module doc hardening bullet, the
  `harden_overlay_window` doc (dropped the tao `WindowState::apply_diff` /
  tao 0.35.3 mechanism; kept the why for the other bits), the
  `reassert_hardening` doc (“Tauri event loop thread” → thread that owns the
  windows), the `on_league_foreground` comment, and the
  `install_foreground_hook` doc (“same thread as the Tauri event loop” → thread
  that runs the UI event loop). Why the old text was false: the desktop host
  is `NoShellWindow` (`companion-app/src/desktop/host.rs`) whose
  `run_on_main_thread_boxed` is `spawn_blocking`, and the overlay process
  (winit, `companion-overlay/src/window.rs`) owns window styles — no tao/Tauri
  shell window exists. Post-edit grep `tao|Tauri` in `companion-win/src`: 0.

- **#80 (also #79, #81, #82, #84) — visibility in `win_overlay.rs`.**
  `rect_covers_monitor`, `is_league_game_window_class`, `overlay_above_target`,
  `harden_overlay_window`, `reassert_hardening`: `pub fn` → `fn`.
  Proof of zero external users: repo-wide grep of the five names hits only
  internal call sites in `win_overlay.rs` and its child `mod tests`;
  `companion-win` has no `tests/` directory; `companion-app` calls only
  `win_overlay::{install_foreground_hook, league_game_is_foreground,
  reassert_and_check, league_game_pid, league_game_client_bounds,
  league_monitor_rect, probe_loading_target}` plus the three public types
  (all left `pub`). The desktop `Host::reassert_hardening` impl is a separate
  no-op and never called the win free function. `LEAGUE_GAME_WINDOW_CLASS`
  was already a private `const`.

- **#87 (also #85, #86, #88) — unused re-export in `companion-win/src/lib.rs`.**
  Removed `#[cfg(windows)] pub use companion_backend::overlay_windows::OverlayWindows;`
  and retargeted the module-doc link to
  `companion_backend::overlay_windows::OverlayWindows`.
  Proof: grep `companion_win::OverlayWindows` repo-wide = 0 hits; the app
  imports the trait from `companion_backend::overlay_windows` directly
  (`desktop/host.rs:17`). Note the comment in `crates/companion-win/Cargo.toml`
  (line 12) still mentions the re-export — `Cargo.toml` is not an owned path
  and manifests are never-touch; trivial follow-up for whoever owns it.

Net size: `hold_keys.rs` 5 lines token-changed; `game_config.rs` roughly
+14/−34 (scale helper added, width/height + serde gone); `win_overlay.rs`
5 visibility lines changed, comments rewritten same-size; `lib.rs` net −2.

## Deleted tests

None. No test was deleted, skipped, or weakened. The only test-code removals
are the three assertions on the deleted dead fields `config.width` /
`config.height` inside `test_parse_config` and `test_parse_config_with_comments`
(see #8 above); both tests survive with their `window_mode` assertions, and
`test_parse_config_only_width` is untouched. Findings asking to delete or merge
tests (#29, #32–#37) were refused under rule 6 / the sensitive-file extra rules
(verdict RULE), because the tests call product code and each has a different
input or assertion.

## Cross

- **#1** Ungate pure hold-key functions: in `crates/companion-backend/src/lib.rs`
  (not owned) change `#[cfg(windows)] pub mod hold_keys;` to `pub mod hold_keys;`
  and in `hold_keys.rs` gate only the Win32 parts (`use …GetAsyncKeyState`,
  `key_is_down`, `poll_once`, `spawn_poll`) with `#[cfg(windows)]`. Central
  because the module gate lives outside owned paths and touches key handling.
- **#2** Move `key_name_to_vk` to companion-core: put the function (with the VK
  values) into `crates/companion-core/src/overlay_cards/registry.rs` next to
  `NAMED_KEYS` (line 457, same six names, no VK codes today); delete it from
  `hold_keys.rs`; update `hold_keys.rs` (owned, easy partial) and
  `companion-backend/src/scoreboard_probe.rs:458,553` (not owned) to call
  `companion_core::overlay_cards::registry::key_name_to_vk`.
- **#7** Hud null fields: `companion-ipc/src/payloads.rs` `Hud`
  (`flip_minimap: bool`, `minimap_scale_milli: i64`, `global_scale_milli: i64`)
  vs producer `companion-backend/src/host.rs` `minimap_hud` which writes
  `config.flip_minimap` etc. as `null` when unknown. Central decision (protected
  JSON shape): either make the three fields `Option<…>` in `Hud` and fix all
  constructors/fixtures, or keep the shape and add an ipc test pinning the null
  emission. Verified: producer writes null; no consumer-side failure proven.
- **#39 (+#51–#58, #60)** Twin geometry types: delete `RectPx`,
  `LoadingTarget`, `LoadingTargetProbe` from `win_overlay.rs` (lines ~57–94),
  `use companion_backend::host::{LoadingTarget, LoadingTargetProbe, RectPx};`,
  replace `impl From<RECT> for RectPx` with a private
  `fn rect_px(r: RECT) -> RectPx` (orphan rule forbids the `From` impl for the
  foreign type), adjust `window_rect`/`monitor_rect_for`/`client_bounds`, and
  in `companion-app/src/desktop/host.rs` delete `host_rect` and the probe
  field-mapping (lines ~171–178, 217–240). Types verified field-identical
  (`host.rs:26-53`). Windows-only compile check required; done centrally, not
  here, because the app half is outside owned paths.
- **#40 (+#59)** Visibility decision in three places: backend
  `overlay_window.rs` (`logged_overlay_visible`, `log_visibility`,
  `visibility_reason`), win `on_league_foreground` manual missing-check.
  Exact: add one decision function in backend `overlay_window.rs` (or
  `state.rs`) returning `(visible: bool, reason: &'static str,
  process_missing: bool)`, derive `log_visibility`/`logged_overlay_visible`
  from it, call it from `show_overlay`/`hide_overlay` and from both
  `win_overlay` foreground/background paths. Backend files are not owned.
- **#47** `docs/research/overlays/2026-10-16/ist-loadscreen.md` is a
  2026-10-16 src-tauri map; loadscreen is implemented. Move it to
  `docs/archive/` or add a “superseded by tickets 38/42” header; update the
  only referrers, `tickets/T1.3.md:5,20` and `tickets/T4.1.md:70` (verified by
  grep `ist-loadscreen`: no code references). Docs are outside owned paths.
- **#48** Stale tao/src-tauri module docs remain in
  `companion-overlay/src/window.rs:11,19,27` and
  `companion-backend/src/overlay_window.rs:265-268` (also check
  `overlay_windows.rs`/`startup.rs` headers). Rewrite those to the
  winit/overlay-process state; the `win_overlay.rs` part is done under #49.
- **#61** `BoundRect` in `native_overlay_bridge.rs:37-58`
  (`x/y/width/height: u32`, serde `deny_unknown_fields`, with `valid()` /
  `contains()`) is a different wire shape from `RectPx`
  (`left/top/right/bottom`). The file is never-touch (rule 5); any unification
  (e.g. conversion from `RectPx` at the bridge edge) is central work and must
  not change the `evidenceBinding.gameClientRectPx` serde shape.
- **#62** Win32 primitives duplicated across crates: win
  `find_league_game_window`/`client_bounds`/`monitor_rect_for` vs backend
  `augment_capture::geometry` (Result<String> form) and
  `overlay_windows::native_window::{matches, primary_monitor}`. Exact:
  Option-returning `pub(crate)` helpers (`window_pid`, `client_rect_origin`,
  `monitor_rect`) in backend `overlay_windows.rs` `native_window` module,
  reused by `win_overlay.rs`, without weakening the capture path's stricter
  title/path checks. Backend files not owned; windows-only verification.
- **#67 (+#68, #70, #71)** Monitor/client-rect helpers: backend
  `primary_monitor()` returns `Option<(i32,i32,u32,u32)>` for the primary
  monitor, win `monitor_rect_for` returns `Option<RectPx>` for the game
  window's monitor, `augment_capture::geometry` returns a `Result`. Shapes and
  error handling differ, so no byte-identical merge exists; central change in
  backend `native_window` + win mapping, windows-only check.
- **#69** `companion-overlay/src/selftest.rs:605` `window_rect` and `:1023`
  `ex_style` read helpers duplicate `window.rs` applier reads. Exact: add
  `pub fn rect(hwnd)` / `pub fn ex_style(hwnd)` in the `native` module of
  `companion-overlay/src/window.rs` and route `apply`, the selftests, and the
  raw call in `capture_pixel_checks` through them. Overlay crate not owned.
- **#72 (+#77)** Cached-path-then-parse two-step at `host.rs:294-295`,
  `scoreboard_probe.rs:539-540`, `shell_commands.rs:268-269` (fresh-find
  variant) and `win_overlay.rs:470-472`. Exact: add `cached_game_config()`
  (cached path) and a fresh-find variant in `game_config.rs` (owned file, easy
  partial) and switch the four callers; three callers are outside owned paths.
- **#74 (+#76)** `overlay_process_missing` predicate is byte-identical in
  backend `overlay_window.rs` `log_visibility` and win `on_league_foreground`
  (`!w.exists() || (native.is_active() && native.child_pid().is_none())`).
  Exact: `pub(crate) fn overlay_process_missing(w: &dyn OverlayWindows,
  native: &NativeWindows) -> bool` in backend `overlay_window.rs`, call from
  both sites (reason strings stay at call sites). Backend file not owned.
- **#78** Fullscreen session tuple `(queue_generation.load(Acquire),
  game_hwnd.0 as isize)` built twice in win `configured_fullscreen` /
  `check_exclusive_fullscreen`. Exact: `FullscreenConfig::session(state,
  hwnd)` (or free `session_key`) in backend `overlay_window.rs` with the same
  `Acquire` read and tuple order, called from both win sites. Backend file
  not owned.
- **#83** `WS_EX_TRANSPARENT_BIT`/`WS_EX_TOOLWINDOW_BIT`/`WS_EX_NOACTIVATE_BIT`
  (`companion-overlay/src/window.rs:67-69`) are used only inside that file
  (grep-verified) → make them private there. `hardened_ex_style` must stay
  `pub` (integration test `crates/companion-overlay/tests/window.rs` uses it);
  `client_area_animation_off` narrowing also lives in the overlay crate. The
  `win_overlay` part is done under #80. All outside owned paths.

## Bugs

None classified BUG. No finding was verified to produce faulty runtime
behavior within this ticket’s frame: the closest candidate is #7 (producer
writes `null` into required `Hud` fields), listed under Cross because the fix
touches the protected payload JSON shape and no consumer failure was proven by
reading the code. The RULE items (#41 hardening no-op path, #63 win32
boilerplate, #73 hide gate) are verified duplication/dead-path observations,
not faulty behavior; changing them is forbidden here by the sensitive-file
extra rules (SIMPLIFY / window-style path changes).

## Checks for the orchestrator

No builds/tests/linters were run by this worker (per ticket). Suggested gates,
in order:

1. `scripts/gates.sh rust` (fmt `--check`, clippy `-D warnings`, tests of both
   workspaces). This covers: `game_config.rs` on every target (deleted fields,
   serde import, `scale_milli`, test helpers), and — on the Linux stub build —
   that nothing outside `cfg(windows)` referenced the narrowed items.
2. `scripts/gates.sh win` (clippy for the Windows GNU triple, both workspaces):
   covers `hold_keys.rs` (`pub(crate)` users `scoreboard_probe.rs`,
   `inproc.rs`, `startup.rs` are Windows-only) and `win_overlay.rs`
   visibility narrowing (child tests only).
3. The `windows-app` CI job / a Windows MSVC check of `companion-app`:
   `desktop/host.rs` must still compile against the remaining `pub` surface of
   `companion_win::win_overlay` and must not reference
   `companion_win::OverlayWindows` (grep already shows 0 hits).
4. Doc build for `companion-win` (`cargo doc`) to prove the retargeted
   [`companion_backend::overlay_windows::OverlayWindows`] link in `lib.rs`
   resolves; also confirm no other doc link pointed at the removed re-export.
5. Focused tests worth naming in CI logs: `game_config` module tests
   (`test_parse_config`, `test_parse_config_with_comments`,
   `test_parse_config_only_width`, HUD scale tests), `hold_keys` tests,
   `win_overlay` tests (`rect_covers_monitor_*`, `league_window_class_*`,
   `overlay_above_target_*`).
6. Follow-ups noted but not done here: stale re-export comment in
   `crates/companion-win/Cargo.toml:12`; CROSS items above need owners for
   `companion-core`, `companion-backend/src/lib.rs`, `overlay_window.rs`,
   `overlay_windows.rs`, `host.rs`, `shell_commands.rs`, `scoreboard_probe.rs`,
   `companion-app/src/desktop/host.rs`, `companion-overlay/{window,selftest}.rs`,
   `companion-ipc/src/payloads.rs` and `docs/`.
