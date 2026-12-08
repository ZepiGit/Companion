# Re-review — app shell after FU-A, child identity wiring, embedded assets

Base `d4fb1e8`, uncommitted working tree as of 2026-12-08. Read-only; nothing compiled, run or launched.
Sources checked against the pinned `dioxus-desktop-0.7.10` (`protocol.rs`, `hooks.rs`, `assets.rs`, `webview.rs`) and `dioxus-core` `Callback::call`.

## Verdict: APPROVE

No blocker, no major. All three first-round majors are resolved in code. Six of the seven minors are resolved. m6 (README) is owned by the orchestrator and is already rewritten. The new child-identity wiring and the embedded asset handler are correct on every path I traced. Four new minor findings remain; none of them changes runtime behaviour of the shipped exe today.

---

## First-round findings

| # | Finding | Status | Evidence |
|---|---|---|---|
| M1 | Boot-failure box blocks `--smoke` | **Resolved** | `main.rs:60-63`: under `launch.smoke` the error is logged, written to stderr, and the process exits 1 before any `MessageBoxW`. The `overlay` subcommand exits at `main.rs:41-50`, before the boot and the box. Argument handling, see note A. |
| M2 | `quit_steps()` not wired into `chrome::quit` | **Resolved** | `chrome.rs:48-70` iterates `quit_steps()` with a `match` per `QuitStep`, like `show_window`. Because the code now follows the list, `tests/desktop_quit.rs:4-39` pins the order the code runs: each step exactly once, hide first, tray and overlay before the flush, exit last. Thread and race analysis in note B. |
| M3 | Overlay respawn after quit | **Resolved** | `host.rs:588,615-618,640-657,671-673,728-733`. The interleavings are in note C. The policy is `overlay_child.rs:16-24` (`stopping` → `None`, counters untouched), tested at `tests/desktop_shell.rs:141-157`. |
| m1 | stderr reader dies on non-UTF-8 | **Resolved** | `host.rs:698-714`: `read_until(b'\n')` plus `from_utf8_lossy`. An I/O error still breaks the loop (`:710-713`), but only real pipe errors end it now, not encoding. |
| m2 | Supervision waits on stderr EOF | **Resolved** | `host.rs:766-781`: when the lifecycle finishes first, the reader gets 250 ms, then it is dropped with a warning. When the reader finishes first, the lifecycle is awaited. |
| m3 | tokio `io-util` undeclared | **Resolved** | `Cargo.toml:75`. |
| m4 | Boot-failure text German-only | **Resolved** | `window.rs:67-69`: English line, German line, then the error. `tests/desktop_quit.rs:41-56` pins it. |
| m5 | Dead `overlay-renderer` skip | **Resolved** | No `overlay-renderer` is left in `crates/companion-app/tests` or `src`. |
| m6 | README describes the removed opt-out | **Resolved** (orchestrator) | `README.md:58-61` now says only `COMPANION_OVERLAY=off` disables the process and that `overlayRenderer_v1` is ignored. |
| m7 | Silent second-start exit | **Resolved** | `host.rs:413-416`: `retry_show` returns false on the last attempt, so the final error reaches the `warn!`. `logging::start` runs before `instance::claim()` (`host.rs:56-58`), and the appender writes synchronously (`RollingFileAppender`, no `non_blocking`), so the line survives the following `exit(0)`. |

### Note A — argument handling (M1 follow-up)

`main.rs:37-42` changed from `args.next()` to `peek()`. At `d4fb1e8` the first argument was always consumed, whatever it was. As a result:
- `lol-companion.exe --smoke` (CI `verify.yml:215`) reached `parse_args` with an empty list and started the full `Shell`.
- `-ArgumentList "--remote-debugging-port=9222"` (CI `verify.yml:247`) lost its port.

Both now parse as CI intends. This is a fix, not a regression.

- **`overlay …`:** still recognised only as the first argument. It is consumed (`:43`), and the remaining iterator goes to `cli::run` exactly as before.
- **Second instance:** `boot()` exits inside `instance::claim()` regardless of arguments.
- **Autostart:** the Run key holds only the quoted exe path (`autostart.rs:24-31`), so there are no arguments.
- **Double-click:** no arguments.

`parse_args` (`host.rs:29-46`) ignores unknown arguments, so no existing argument changes meaning.

### Note B — quit thread and exit race (M2 follow-up)

`quit()` is reached from three places, all already inside a Dioxus scope: the tray menu handler, `CloseRequested` in `use_wry_event_handler`, and the titlebar `onclick`. `dioxus::prelude::spawn` runs the task on the Dioxus main thread.

HideWindow, RemoveTray and EndOverlay run synchronously in the task's first poll, before the first `.await`. They therefore run on the UI thread that owns the window and the tray.

- `TrayIcon::set_visible(false)` removes the tray icon synchronously via SendMessage, so the tray is already gone when `process::exit(0)` runs later on the same thread. No race.
- `end_overlay()` takes the `JOB` mutex. At most it waits for one `CreateProcess` plus `bind_child` in `run_child` (`host.rs:666-688`), which takes milliseconds.
- The flush is awaited asynchronously as a `JoinHandle` on the backend runtime, so the event loop keeps running. The window is already hidden at that point, and `flush_caches` is bounded at 3 s (`startup.rs:259-261`).

What changed in the shutdown body: `InProcBackend::shutdown()` was replaced by `hide_overlays_for_exit` plus `flush_caches`. `shutdown()` was only `flush_caches` (`inproc.rs:277-279`), so the only addition is the hide.

### Note C — stop flag interleavings (M3 follow-up)

`end()` stores `STOPPING` (Release) before it locks `JOB` in `forget_job()`. `run_child` re-checks `STOPPING` under the same lock before it spawns (`:668-673`).

- **Spawn in flight when `end()` runs:**
  - If `run_child` holds the lock first, it spawns, binds and stores the job. `end()` then takes and drops the job, and KILL_ON_JOB_CLOSE kills the child.
  - If `end()` holds the lock first, `run_child` sees `STOPPING` and returns `Ok(())` without spawning.
  - If `bind_child` fails, `kill_on_drop` ends the half-started child.
- **Handshake finishing after `end()`:** `set_child(Some)` happens under `JOB` only when `!STOPPING && job.is_some()` (`:728-741`), so a stopped child can never be re-registered.
- **Pause in progress:** after `sleep`, the `while !STOPPING` condition (`:640`) ends the loop.
- **Child exits during the flush:** `respawn_pause(..., stopping = true)` returns `None` (`:646-651`), and the give-up error is suppressed (`:652-654`).
- **Deadlock:** `JOB` → `native_windows.overlay.child` is the only nesting. `overlay.child` is a leaf lock, and `set_child` takes nothing else (`overlay_windows.rs:406-411`). Its other holder, `resolve` → `native_window::matches/find` (`overlay_windows.rs:276-281,313-357`), checks the owner pid before calling `GetWindowTextW`. It therefore never sends `WM_GETTEXT` to a window of the main thread, which may be blocked in `forget_job`.
- **Normal crash:** `STOPPING` stays false. `respawn_pause` returns the 1/2/5 s ladder, and the loop spawns again.

---

## Child identity wiring (new)

- **Real child pid:** `pid` is `child.id()` of the tokio `Command` that spawns this exe with `overlay --pipe --host-pid` (`host.rs:674-688`). The same pid is passed to `bind_child`, `accept(pid)` and `ChildProcess { pid }`.
- **`set_child(None)` on every end path.** The `ChildRegistration` guard is created first in `run_child` (`:662`), so its `Drop` runs:
  - on an early `?` (`current_exe`, lock poisoning, spawn, `bind_child`);
  - on the stopping early return;
  - when the lifecycle ends, through `drop(child_registration)` (`:756`), whether through served error, served `Ok`, or `child.wait()` winning the `select!`;
  - on cancellation of the future.

  `forget_job()` (`:832-840`) also clears it, under `JOB`, both from `end()` and after every child exit (`:760`).
- **No stale registration across a respawn:** the previous attempt's guard is dropped before `run_child` returns, and the next attempt registers only after its own handshake.
- **No stale registration after `end()`:** `forget_job` clears the registration under `JOB`, and the handshake guard prevents a later `Some`.

No finding.

---

## Embedded assets (new)

- **Handler wins over the filesystem.** `desktop_handler` (`protocol.rs:76-81`) asks `asset_handlers.has_handler(path.split('/').nth(1))` before `dioxus_asset_resolver::native::serve_asset` (`:83`).
  - The document is `dioxus://index.html/`, served as `http://dioxus.index.html/` on Windows (`webview.rs:368`, `protocol.rs:16-22`), and the only path `index_request` serves is `/` (`protocol.rs:111-113`).
  - Relative `assets/brand-mark.svg` and `assets/ranks/<tier>.svg`, and the `url("assets/fonts/….ttf")` inside the inline `<style>` (`app.rs:39-51`, `variants.css:7,14`; URLs in an inline style resolve against the document base URL), all become `/assets/…`. The first segment `assets` matches the handler.
  - The app changes only the hash (`trends/route.rs:18-27` writes `#/champions/…` via `replaceState`), so the base path stays `/`.
  - `font-src 'self'` and `img-src 'self'` in the CSP (`index.rs`) cover the same origin.
- **Registered before the first request.** `index_html()` references no asset. `AppWithState` is the only child of `Shell` (`main.rs:171`), so its hook (`app.rs:79-96`) runs during the initial rebuild, before any edit reaches the webview. The boot image (`app.rs:264`), the titlebar (`titlebar.rs:53`) and the style element all come from that tree.
- **Stays registered for the app's lifetime.** `use_hook_with_cleanup` removes the handler only when `AppWithState` is dropped (`hooks.rs:99-110`). `AppWithState` is not under a `Remount` and is never conditionally rendered. The `if try_consume_context::<DesktopContext>()` around the hook is constant per instance: the context is provided at root (`webview.rs:519`).
- **Runs in scope.** `Callback::call` enters the runtime and the scope itself (dioxus-core `events.rs:519-526`).
- **Path handling** (`embedded_assets.rs:58-86`):
  - The query and fragment are split off before the single percent-decode.
  - The lookup is an exact whitelist match after stripping one `assets/` prefix, so traversal (`..`, `%2e%2e`, `%252e`, backslash, NUL) can never reach a file.
  - Invalid escapes return `None`, which becomes a 404.
  - All of this is pinned by `tests/desktop_assets.rs:136-162`.
- **Coverage:** every URL the app builds is in the table:
  - the brand mark;
  - the 7 rank SVGs, matching `RANK_EMBLEM_TIERS` (`companion-core/src/profile_overview/ranks.rs:68-83`) and the picker values (`champs_model.rs:340-368`; "all" renders no image);
  - both fonts.

  The OFL text and the CSS sheets are not requested by URL.
- **Nothing else needs the `assets` folder beside the exe.** The only `current_exe` uses are logging (`main.rs:86`), the autostart value (`host.rs:525`) and the child spawn (`host.rs:665`). `Dioxus.toml` declares no resources. No other runtime read relative to the exe exists. Removing the copy step from `launch-latest.ps1` is therefore safe. It also fixes the NSIS bundle, which never shipped the folder.
- **wasm:** the handler is under `#[cfg(windows)]`, so the web build keeps its URL behaviour. The module itself is not gated (minor n2).

---

## New findings

### Blocker
None.

### Major
None.

### Minor

**n1 — CI still stages `assets/` beside the exe, and the CDP smoke never loads an asset, so the embedded path has no end-to-end proof**
`.github/workflows/verify.yml:229-237`, `tests/preview/next/native-smoke.spec.js`, `CLAUDE.md:206`

- **Problem:** the step "Stage the assets next to the exe" and its comment ("Dioxus serves /assets/ from the directory beside the executable") now describe the replaced mechanism. `native-smoke.spec.js` contains no asset, image or font assertion. A regression that unregisters the handler (for example, moving it below a `Remount`) would fall back to the staged folder on CI and stay green. The live folder no longer has the files, so it would break only there.
- **Fix:**
  - Delete the staging step.
  - In `native-smoke.spec.js`, assert that the titlebar and loading `img[src="assets/brand-mark.svg"]` have `naturalWidth > 0`, and that `await document.fonts.ready; document.fonts.check('12px "JetBrains Mono"')` is true.
  - Update `CLAUDE.md:206` ("eine Exe plus Assets" → one exe, assets embedded). Orchestrator-owned files.

**n2 — `embedded_assets` is compiled into the wasm crate**
`crates/companion-app/src/desktop/mod.rs:10,18`, `src/lib.rs:14`

- **Problem:** `pub mod desktop` is built for wasm, and `EMBEDDED_ASSETS` is a `pub static` holding about 230 KB of fonts. Nothing on wasm references it, so wasm-ld's section GC should drop it. [INFERENCE] I did not inspect a fresh `dist-next` wasm, because none newer than the change exists.
- **Fix:** gate `mod embedded_assets;` and its re-export with `#[cfg(not(target_arch = "wasm32"))]`. `tests/desktop_assets.rs:1` is already gated the same way, so no test changes.

**n3 — The URL-coverage test does not scan `companion-core`**
`crates/companion-app/tests/desktop_assets.rs:51-59`

- **Problem:** `rank_tier_icon_url` in `companion-core/src/profile_overview/ranks.rs:82` builds `assets/ranks/{tier}.svg` outside the scanned `companion-app/src`. Today it is covered only because the table embeds every file in `assets/ranks/`. A new emblem tier added to `RANK_EMBLEM_TIERS` without an SVG would 404 in the desktop app, and the test would stay green.
- **Fix:** check every tier against the table, for example with `for tier in [..] { assert!(embedded_asset(&rank_tier_icon_url(tier).unwrap()).is_some()) }`, or extend the scan to `../companion-core/src`.

**n4 — `InProcBackend::shutdown` lost its last production caller**
`crates/companion-backend/src/inproc.rs:277-279`

- **Problem:** `chrome::quit` no longer calls it, and the only remaining caller is the test at `startup.rs:372`. Keeping it leaves a second, divergent shutdown path that lacks `hide_overlays_for_exit`.
- **Fix:** delete it and call `flush_caches` directly in the test (clean cutover).

---

## Regressions against `d4fb1e8` in the reviewed files

None found.

- **New behaviour:** the overlay child's stderr is now piped into the app log (`host.rs:681`), where before it was inherited from a release GUI process with no console. This is intended, and the child's `attach_parent_console` keeps an existing redirection.
- **Not reviewed:** `settings/overlay/*.rs` and `tests/overlay_chains.rs` also changed in this working tree; they are outside this review's file list.
