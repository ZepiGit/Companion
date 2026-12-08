# Review — app shell (tickets A, F, B app side)

Base `d4fb1e8`, uncommitted working tree as of 2026-12-08. Read-only review; nothing compiled or run.
`host.rs` lines that belong to the concurrent `set_child`/`ChildRegistration`/`primary_monitor` follow-up were not reviewed.

## Verdict: CHANGES_REQUIRED

No blockers. Ticket A's core fix holds: `supervise` no longer reads `overlayRenderer_v1` or waits on storage, so a plain start always spawns the child unless `COMPANION_OVERLAY=off` is set. The quit path now runs on the Dioxus main thread inside Shell's scope. Tray menu, CloseRequested and titlebar handlers all run under `runtime.in_scope(Shell)`, so `consume_context::<DioxusTray>()` resolves. `TrayIcon::set_visible(false)` sends `WM_USER_HIDE_TRAYICON`, which runs `remove_tray_icon` (NIM_DELETE) synchronously through SendMessage (tray-icon 0.21.3). That is correct. Three major findings remain.

---

## Major

### M1 — A boot-failure message box blocks `--smoke` runs indefinitely
`crates/companion-app/src/main.rs:57-76`

- **What is wrong:** every `boot()` error shows a modal `MessageBoxW` and waits for a click before `process::exit(1)`. `launch.smoke` is already parsed at `main.rs:55`, but it is ignored here.
- **Why it matters:** the CI `native-smoke` job runs the same exe with `--smoke`. If `boot()` fails there (data dir, WebView2 profile dir, log dir, runtime build, `startup::start`), the job hangs until the runner timeout instead of failing at once with exit code 1. The assignment says a message box must never block CI smoke runs.
- **Fix:** show the box only when `!launch.smoke`. In smoke mode, log the error and `eprintln!` it, then `exit(1)`. Cheaper still: skip the box whenever stderr is attached (debug/console builds).

### M2 — `quit_steps()` is not wired into `chrome::quit`, so its test pins nothing
`crates/companion-app/src/desktop/window.rs:48-65`, `crates/companion-app/src/desktop/chrome.rs:43-62`, `crates/companion-app/tests/desktop_quit.rs:4-15`

- **What is wrong:** ticket F asked that `chrome::quit` "executes exactly these steps", mirroring `show_window`, which iterates `restore_steps()` (`chrome.rs:27`). `quit_steps()` has no caller outside the test. `quit()` hard-codes its own order. `quit_hides_the_window_and_ends_the_tray_and_overlay_before_flushing` only compares the array with itself.
- **Why it matters:** the runtime order is correct today, but someone can reorder `quit()` (for example, put the flush before `end_overlay` or the tray removal) and the test stays green. It gives false assurance about the exact ghost-tray/overlay defect this ticket fixes.
- **Fix:** drive `quit()` from `for step in quit_steps() { match step { HideWindow => …, RemoveTray => …, EndOverlay => …, Flush | Exit => break } }`, followed by the spawned `quit_sequence`. `Flush` and `Exit` are the tail executed on the runtime; you can assert that with `debug_assert_eq!(&quit_steps()[3..], [Flush, Exit])`. If you don't wire it, delete `QuitStep`/`quit_steps` and the tautological test rather than keep dead code.

### M3 — The supervisor respawns the overlay child after quit has ended it
`crates/companion-app/src/desktop/host.rs:610-612` (`end()`), `:622-646` (`supervise`)

- **What is wrong:** `chrome::quit` → `end_overlay()` → `end()` → `forget_job()` closes the job, which kills the child. `run_child` returns, `respawn_pause` returns a pause (1 s, or 1 s again after a ≥60 s child — the normal in-game case), and `supervise` spawns a fresh child. Quit then still waits up to `FLUSH_BOUND` (3 s, `companion-backend/src/startup.rs:253`) before `process::exit`. The concurrent handshake guard returns `Ok(())` when the job slot is empty, which also counts as a death and leads to another respawn.
- **Why it matters:** if the flush takes longer than the pause, a new overlay process starts while the app is "closed" — the "several instances" symptom again. `hide_overlays_for_exit` has already run, so the new child receives fresh state and can draw. The job close at process exit kills it afterwards. The F acceptance "overlay child is ended before the flush" holds only by timing. [INFERENCE] How often it happens depends on the real flush duration, which is usually milliseconds. The behaviour itself is certain, and it already existed at `d4fb1e8`.
- **Fix:** add a `static STOPPED: AtomicBool` in `mod overlay`. `end()` sets it before `forget_job()`. `supervise` returns when it is set (check after `run_child` and again after the sleep). `run_child` refuses to spawn while it is set.

## Minor

### m1 — The stderr reader stops draining on the first non-UTF-8 line, and the child then dies on its next `eprintln!`
`crates/companion-app/src/desktop/host.rs:676-690`

- **What is wrong:** `BufReader::lines()` returns `InvalidData` for non-UTF-8 bytes. The `Err` arm breaks, `forward_stderr` ends, and the pipe's read end is dropped while the child lives on. The child writes many `eprintln!` records (`companion-overlay/src/cli.rs:375,688,769…`). After that, each write fails with a broken pipe, which is not EBADF, so `eprintln!` panics ("failed printing to stderr") and the overlay process crashes.
- **Why it matters:** non-UTF-8 output can come from foreign C code in the child, such as GPU-driver or GL debug output in the ANSI code page. [INFERENCE] This is rare. `lines()` also buffers an unbounded line.
- **Fix:** loop over `read_until(b'\n', &mut buf)` with `String::from_utf8_lossy`. Optionally cap the line length. On an I/O error, keep the handle and break only at EOF, so the pipe is never closed while the child is alive.

### m2 — Supervision depends on stderr EOF
`crates/companion-app/src/desktop/host.rs:745` (`tokio::join!(lifecycle, forward_stderr)`)

- **What is wrong:** `run_child` returns only after both the child has exited and stderr has reached EOF. If any other process holds an inherited copy of the write end, `run_child` never returns, and the overlay is never respawned after a crash.
- **Why it matters:** the inheritable child-side handle exists briefly in the host during spawn. `std` serialises its own `CreateProcess` calls, but the child is spawned from `boot()` concurrently with WebView2 environment creation. [INFERENCE] I did not check whether the WebView2 loader launches with `bInheritHandles=TRUE` and no handle list.
- **Fix:** after `lifecycle` completes, give the reader a bounded grace period, for example `tokio::time::timeout(Duration::from_secs(2), forward_stderr)`. Run it as a `select!`/`join` with a timeout on the reader half only, and drop the reader afterwards.

### m3 — Implicit tokio `io-util` feature
`crates/companion-app/Cargo.toml:75`

`AsyncBufReadExt`/`BufReader` need tokio's `io-util` feature. It compiles today only through feature unification with another crate. Add `"io-util"` to the app's tokio features so a dependency change cannot break the build.

### m4 — Boot-failure text is German-only
`crates/companion-app/src/desktop/window.rs:67-69`

`boot_failure_text` hard-codes "LoL Companion konnte nicht gestartet werden." The app defaults to English, and CLAUDE.md requires visible text in en/de/es/ko. Prefs are unavailable at boot, so either use a neutral English text with the error, or pick the language from `GetUserDefaultUILanguage`. Ticket F does not cover the existing hard-coded German tray menu labels.

### m5 — Leftover renderer-row skip in an SSR helper
`crates/companion-app/tests/overlay_ssr.rs:446-450`

`text_content` still skips `id == "overlay-renderer"`, although its doc comment was changed to "The text content of a node". That node no longer exists. Remove the branch (clean cutover) so a future element with that id is not silently excluded from text assertions.

### m6 — README describes the removed opt-out
`README.md:58-61`

The README still says to switch off „Natives Overlay“ in the settings or set `overlayRenderer_v1 = webview`, and that `COMPANION_OVERLAY=native` overrides the key. All three are now wrong: only `COMPANION_OVERLAY=off` disables the process. CLAUDE.md rule 8 requires the user docs to match; the orchestrator owns README and CHANGELOG.

### m7 — D7 second-start silent exit is still open
`crates/companion-app/src/desktop/host.rs:58-61`

A second start whose show request is not delivered still calls `exit(0)` without logging anything. Ticket F made `host.rs` read-only, so this part of D7 is not addressed. A `tracing::warn!` from `ask_primary_to_show` on its failure path, before exit, would close it.

---

## Checked, no finding

- **Overlay subcommand:** the dispatch still comes first. The panic hook is installed after it, so the `overlay` child and `--selftest` never get the hook or the box. A second start exits inside `boot()` before any box.
- **Job object and `--host-pid`:** handling is kept. `bind_child` still runs before accept. `kill_on_drop` is kept. The reader is joined, not detached, so it does not leak per attempt.
- **Respawn policy:** the counter resets after a ≥60 s lifetime. The 1/2/5 s ladder is kept. Giving up after 5 deaths of <10 s each is logged once (as ticket A specifies). A failing `current_exe()` counts as a quick death and ends in a logged give-up.
- **Logging:** the filter adds `overlay_child=info`. Panic, boot-failure and start lines use the `companion_app::desktop` target, which the filter passes. `quit_sequence` matches the former `shutdown()`, which was only `flush_caches`.
- **Icons:** `icon_from_memory` decodes PNG through `image` 0.25 with `png` 0.18 in `Cargo.lock`, and the icons are valid RGBA PNGs. `with_icon` runs after `window_config`, so dioxus does not substitute its default icon (`webview.rs:236`).
- **Ticket B:** no reference to `overlay-renderer`, `settings.overlay.native`, `NativeSwitch` or `change_native` remains in `crates/` or `tests/`, apart from m5. The manifest count of 2 matches `#auto-start, #minimize-tray`. The deleted Playwright and Rust tests pinned only the removed switch. The new `retired_renderer_values_do_not_change_overlay_settings` asserts real behaviour (stored values do not change the DOM).
- **New tests:** the `overlay_process_wanted` and `respawn_pause` tests assert behaviour (ladder, reset, streak, give-up), not constants.
