# Process topology: what a default start creates (build-39)

Read-only diagnosis, 2026-12-08. Target: `%OUT%\lol-companion.exe` (byte-identical to `build-39`, 55 036 928 B, 12-03 11:01).
Nothing was built, started or edited. Live checks were read-only: process list, registry queries, PE header and resource reads, and SQLite `SELECT`s on the user's store.

Legend: **[P]** proven by code path and/or an artifact read; **[INFERENCE]** reasoned, not observed.

---

## 0. Short answer

- In code, a default start creates **one** main `lol-companion.exe` (window, tray, in-process backend). It also creates **one** overlay child `lol-companion.exe overlay --pipe --host-pid <main>` and the usual 5–7 `msedgewebview2.exe` children. This is the intended design (ADR 0001). The extra `lol-companion.exe` did not exist in the Tauri era. **[P]**
- **This user's next default start spawns no overlay process at all.** The live store holds `overlayRenderer_v1 = "webview"`, and since ticket 63 that value means "nobody draws the overlay". The backend still logs `visible=true`. This is the main defect for goal 2. **[P]**
- Plausible sources of "several instances", none of them a second main process from build-39:
  - **Ghost tray icons.** Quit calls `std::process::exit` without dropping the tray icon. Every start/quit cycle can leave one more generic-Dioxus tray icon with no tooltip. **[P] code / [INFERENCE] sighting**
  - **Old Tauri builds without a single-instance lock.** These are still in `%OUT%\build-33..36` and on the Desktop. Concurrent runs are proven in the 12-02 log. **[P]**
  - The overlay child plus the WebView2 children. Without a PE icon or VERSIONINFO, Task Manager shows them as bare `lol-companion.exe`. **[P] no resources / [INFERENCE] TM label**

---

## 1. Inventory of a default start (double-click, no args)

| # | Process / command line | Created by | Purpose | Top-level windows / tray | Intended? |
|---|---|---|---|---|---|
| 1 | `%OUT%\lol-companion.exe` | Explorer / `.lnk` | Logging, single-instance mutex and show-pipe listener, in-process backend (tokio: LCU, Live Client, providers, SQLite), WinEvent foreground hook, overlay supervisor, Dioxus window | Frameless 1080×720 "LoL Companion" window with a taskbar entry. **One** tray icon (menu "Anzeigen/Beenden", generic Dioxus icon, no tooltip). Hidden tao/tray message windows. | yes |
| 2 | `lol-companion.exe overlay --pipe --host-pid <#1>` | #1, `host.rs:666-678` | egui overlay plus loadscreen, fed over `\\.\pipe\LoLCompanion.Overlay.<SID>` | "LoL Companion Overlay" and "LoL Companion Loadscreen": both hidden at start, topmost, transparent, click-through, `with_taskbar(false)`, never active (`cli.rs:1017-1030`, `panels/loadscreen.rs:193-208`). **No tray** (no tray code in the overlay, backend or win crates). **No console.** | yes, but **not spawned for this user now** (D1) |
| 3 | `msedgewebview2.exe` ×~5-7 (browser, GPU, network and storage utilities, renderer, crashpad) | WebView2 runtime under #1 | Renders the Dioxus page. Profile `%APPDATA%\dev.miche.lolcompanion\webview2` (`desktop/paths.rs:43-54`) | none of their own | yes (also in the Tauri era) **[INFERENCE: count]** |
| 4 | second `lol-companion.exe` (another double-click) | user | Fails to claim the mutex, writes `show` to `\\.\pipe\LoLCompanion.Show` (≤50×100 ms) and exits 0 | none | yes, transient (`host.rs:57-60, 404-415`) |
| 5 | `cmd /C start "" <url>` | #1, only on "open release page" | Opens the browser, `CREATE_NO_WINDOW` (`updates.rs:142-157`) | none | yes, transient |
| — | none | — | No updater, no self-restart, no injector. `native_overlay_bridge` only *serves* a pipe (`startup.rs:125-128`, `native_overlay_bridge.rs:382-389`). The only `Command::new` of the overlay is `host.rs:667`. | — | — |
| X | `build-33..36\lol-companion.exe`, `Desktop\lol-companion (1|2|4).exe` | user / old shortcuts | Tauri builds: **no mutex**, same data dir, log dir and NativeOverlay pipe name | full second app with its own tray | **no**: stale, can coexist (D3) |

Console question: release builds set `windows_subsystem = "windows"` (`crates/companion-app/src/main.rs:16`). The PE header of `%OUT%\lol-companion.exe` reads **subsystem = 2 (GUI)**. `build-37\lol-companion.exe` and `build-37\companion-overlay.exe` read **3 (console)**, so build 37 did pop console windows; fixed in 3bfbd00. The `overlay` subcommand calls `AttachConsole(ATTACH_PARENT_PROCESS)` and never `AllocConsole` (`crates/companion-overlay/src/cli.rs:177-216`). Its parent is the GUI main process, which has no console, so nothing flashes. **[P]**

---

## 2. Answers to the six questions

**Q1. Processes, windows, tray:** see the table. The overlay child has no taskbar entry, no console and no tray icon. **[P]**

**Q2. Single instance:**
- **Mechanism.** `CreateMutexW(Local\LoLCompanion.SingleInstance)` (`host.rs:353, 387-401`). It is path-independent, so builds ≥37 exclude each other wherever they live. The handle is never closed, so the mutex lives for the whole process.
- **Second double-click.** The secondary writes `show` (retrying `NotFound` and `PIPE_BUSY` ×50, `single_instance.rs:43-55`) and exits 0. The primary's pipe thread sets `SHOW_PENDING` and wakes the loop. Then `show_window()` does unminimize → visible → focus (`main.rs:88-101`, `chrome.rs:24-34`).
- **Overlay subcommand.** It is dispatched before `boot()` (`main.rs:38-50`), so it never claims the mutex. This is correct.
- **Autostart.** There is no Run entry now: `HKCU\…\Run` has no Companion value and `COMPANION_OVERLAY` is unset. If enabled, the value is pinned to `current_exe()` at the time of the click (`host.rs:543-548`, `autostart.rs:25-36`). A logon start of an old path would then capture every later manual start (D8).
- **Stale instances.** A different path does not mean a different mutex for builds ≥37. The Tauri builds 33–36 have no mutex at all: grep for `LoLCompanion.SingleInstance` finds 0 hits in build-33..36 and 1 in build-37..39. `src-tauri/src/main.rs` at `67c0e2e^1` has 0 occurrences of "instance". **[P]**

**Q3. Overlay child lifecycle:**
- **Spawn.** The child is spawned once storage has initialised and `overlayRenderer_v1 != "webview"`, or `COMPANION_OVERLAY=native` (`host.rs:611-622, 639-660`).
- **One child at a time.** The supervisor loop is sequential. Each round kills the child (`start_kill`) and closes its job before sleeping 1/2/5 s and respawning (`host.rs:624-636, 700-711`).
- **Host death.** The child is assigned to a job with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` (`host.rs:715-746`). Any host exit (quit, crash, End task) closes the job handle and kills the child. Quit also drops the job explicitly (`chrome.rs:47`, `host.rs:597-601`). `kill_on_drop(true)` covers a bind failure (`host.rs:677`).
- **Child side.** It accepts only a server whose PID equals `--host-pid` (`companion-ipc/src/pipe.rs:442-460`). On connect failure or EOF it calls `note_host_eof` and closes (`cli.rs:693-716, 864-870, 905-911`). The child never reconnects; the host respawns it.
- **Orphan risk:** negligible **[P]**.
- **Gaps.** A child's exit code and stderr are discarded, and the respawn loop is unbounded and never resets (D4).
- **Quit race [INFERENCE].** During quit, the supervisor can respawn once inside the ≤3 s flush window. The process exit kills that new child too.

**Q4. Default start outside the launcher:**
- **Paths.** Data is in `%APPDATA%\dev.miche.lolcompanion` (`companion-backend/src/paths.rs:16-28`). Cache is in `%LOCALAPPDATA%\dev.miche.lolcompanion` (`desktop/paths.rs:26-37`) and logs in `…\logs` (`backend paths.rs:32-37`). These are the same folders the Tauri app used.
- **Exe-relative resolution.** The overlay exe comes from `current_exe()`. Assets resolve against the **exe directory**, not the working directory (`dioxus-asset-resolver-0.7.10/src/native.rs:52-58, 152ff`). Nothing depends on the working directory.
- **What only the launcher provides.** Only `launch-latest.ps1 -Sync` populates `%OUT%\assets` (`scripts/launch-latest.ps1:157-172`). Any other copy of the exe lacks the brand mark, rank SVGs and JetBrains Mono (D5). `target\release` has no `assets\`, verified.
- **WebView2Loader.dll is not needed.** The exe contains no `WebView2Loader` string, and the build-38/39 archive folders have no DLL. `%OUT%\WebView2Loader.dll` is a leftover from build-37 (12-02 20:04). **[P]**
- **Shortcut.** `LoL Companion (latest).lnk` points to `%OUT%\lol-companion.exe` with no args and working directory `%OUT%`. Read via WScript.Shell; written at `launch-latest.ps1:98-100`.

**Q5. Tauri comparison:**
- Before `1474460` / `67c0e2e^1`, the overlay and loadscreen were **in-process WebView windows** of the single Tauri exe: `src-tauri/tauri.conf.json:15-55` defines labels `main`, `overlay` and `loadscreen` with `skipTaskbar`, `visible:false` and `alwaysOnTop`.
- The Tauri tray had the app icon and the tooltip "LoL Companion" (`src-tauri/src/main.rs:741-748`). It quit through `app.exit(0)`, which tears down the tray.
- There was no single-instance lock and no autostart.
- The rewrite moved the overlay into its own egui process (ADR 0001 `docs/adr/0001-rust-rewrite-dioxus-egui.md:23`). Since 3bfbd00 this is the same exe with a subcommand.

> **For the user (3 sentences):** Since the rewrite, the in-game overlay runs as its own small program, a second `lol-companion.exe` that the app starts itself. The app ends it together with the main program, and the `msedgewebview2.exe` entries are the built-in browser that draws the main window, so one Companion means two `lol-companion.exe` plus several WebView2 helpers. That much is intended. Real bugs are: several tray icons left behind after quitting, old pre-rewrite versions that can still run alongside the new one, and the "Native overlay (beta)" switch, which in your settings currently turns the overlay off completely.

**Q6. Defaults that break a plain start:**
- **Window:** Dioxus keeps the window hidden until the first rebuild, then shows it (`dioxus-desktop-0.7.10/src/app.rs:258-261, 301-303`). Release builds restore no position, so the OS places the window. Nothing starts it in the tray (`minimizeTray_v1` is absent in the store, so closing quits). **OK [P]**
- **Backend:** it starts in `boot()` before the window (`host.rs:62-68`). **OK**
- **Overlay child:** spawned only conditionally. **Broken for this store (D1).**
- **Exit paths:**
  - secondary start: 0
  - quit: 0
  - smoke: 0
  - overlay subcommand: 0, 1 on error, 2 for usage
  - `boot()` error: panic in a GUI process, so nothing is visible (D7)

---

## 3. Defects, ranked

### D1. CRITICAL: the overlay process is never started for this user; the backend still claims `visible=true` [P]
- **Evidence.**
  - `SELECT … FROM app_state` on `%APPDATA%\dev.miche.lolcompanion\state.sqlite3` → `overlayRenderer_v1 = "webview"`.
  - `supervise` reads the value through `wait_for_native` → `!= Some("webview")` is false → `if !native { return; }` (`crates/companion-app/src/desktop/host.rs:611-622, 656`).
  - Without the child, `activate_native_windows` never runs. `Handle::overlay_windows()` stays on the shell sink (`companion-backend/src/host.rs:202-224`), which on desktop is `NoShellWindow` (all no-ops, `host.rs:179-212`). Nothing paints.
  - The window logic keeps logging `Overlay-Fensterentscheidung visible=true reason="in_game_foreground"` (`.scratch/overlay-regression/logs/companion.2026-12-08.log`, first lines).
- **Why the value exists.**
  - Before ticket 63, `"webview"` meant "the Tauri webview windows draw" and was the default. See `1474460^:crates/companion-core/src/overlay_cards/native.rs` ("`webview` … the default", `is_native = stored == Some("native")`).
  - Ticket 63 deleted those windows but kept the switch. Its off position still writes `"webview"` (`settings/overlay/runtime.rs:838`, `globals.rs:253-271`).
  - The UI text still promises "instead of the app windows" (`companion-core/src/settings_model.rs:601-612`).
  - Byte scan: the WAL holds 7 page images with `overlayRenderer_v1webview` and none with `native`. The checkpointed main file (mtime 12-07 23:25) has no such row. So it was most likely written after 12-07 23:25 **[INFERENCE]**. The writer is the switch or a settings import (`inproc.rs:540`).
- **Second trigger, same symptom.** If storage init fails or takes longer than 60 s, `is_initialized()` stays false (`companion-backend/src/storage.rs:464-466`). `wait_for_native` then returns `false` after 1200×50 ms (`host.rs:639-660`): no overlay for the session and no log line.
- **Workaround now (no code).** Turn "Natives Overlay (Beta)" on and restart Companion, or start with `COMPANION_OVERLAY=native`.
- **Minimal fix.** Clean cutover: there is only one renderer.
  1. `host.rs` `overlay::supervise`: always run the respawn loop. Delete `wait_for_native`. Keep `COMPANION_OVERLAY` only as an explicit dev "off" (`=off`) or drop it, and update the comment at `host.rs:612`.
  2. Remove the switch: `settings/overlay/globals.rs:253-281` and `runtime.rs:830-845` (`change_native`), the `native` part of the overlay model, the i18n rows `settings.overlay.native*` in `settings_model.rs`, and `companion-core/src/overlay_cards/native.rs`.
  3. Keep `PrefKeys::OVERLAY_RENDERER_V1` and the 55-key contract list (stable keys are never renamed); the key simply becomes unread.
  4. Tests:
     - Delete or update the pins `crates/companion-app/tests/overlay_ssr.rs:658-691`, `tests/overlay_chains.rs:1166-1174`, `companion-core/tests/overlay_cards.rs:1725ff`, `tests/preview/next/overlay.spec.js:29-41`.
     - Change `tests/preview/interaction-manifest.js:7` (`desktop-switches` count 3 → 2).
     - **Add:** extract a pure `desktop::overlay_process_wanted(env: Option<&str>) -> bool` (non-cfg, so Linux CI runs it). Test in `tests/desktop_shell.rs` that a stored `"webview"` or a failed storage init still starts the overlay process.
  5. Optional (covers D9): log `renderer=none|native` with each window decision.

### D2. HIGH: quit leaves ghost tray icons and does not tear down visibly [P code / INFERENCE sighting]
- **Evidence.**
  - `chrome::quit` (`crates/companion-app/src/desktop/chrome.rs:43-53`) spawns `shutdown().await; std::process::exit(0)` on a tokio worker.
  - The tray icon lives in Dioxus context (`dioxus-desktop-0.7.10/src/trayicon.rs:45`, created at `main.rs:78`). Its only removal is `Drop` → `Shell_NotifyIconW(NIM_DELETE)` (`tray-icon-0.21.3/src/platform_impl/windows/mod.rs:270-273`), and `process::exit` skips it. Explorer keeps such an icon until the mouse passes over it.
  - The icon is the generic Dioxus fallback: `init_tray_icon(menu, None)` → `default_icon()` → resource 32512 is absent (`default_icon.rs:166-172`). It has no tooltip, so several leftover icons look like several unknown instances.
  - Tray-Quit leaves the window visible for up to `FLUSH_BOUND` = 3 s (`startup.rs:253`).
  - The contract that already exists, `startup::quit_sequence` / `hide_overlays_for_exit` (`companion-backend/src/startup.rs:276-297`), is only called from tests (grep). The Tauri shell used `app.exit(0)` (`67c0e2e^1:src-tauri/src/main.rs:748, 771`).
- **Minimal fix.** In `chrome::quit`, while still on the Dioxus thread:
  1. Hide the window.
  2. Remove the tray: `consume_context::<dioxus::desktop::trayicon::DioxusTray>()`, then `set_visible(false)` (NIM_DELETE). The handlers that call `quit` already run in Shell's scope.
  3. `end_overlay()`.
  4. Then `startup::quit_sequence(|| hide_overlays_for_exit(&handle), flush_caches(…), || std::process::exit(0))`.
  - **Test:** mirror `window::restore_steps()` with a pure `quit_steps() -> [HideWindow, RemoveTray, EndOverlay, Flush, Exit]` in `desktop/window.rs`. Assert the order in `tests/desktop_shell.rs`; `quit_sequence` ordering is already pinned in `startup.rs:437-460`.

### D3. HIGH (cause of "several instances"): pre-rewrite Tauri builds run next to the rewrite [P]
- **Evidence.**
  - Log `.scratch/overlay-regression/logs/companion.2026-12-02.log`: lines 22 and 30 contain `lol_companion: Companion-Diagnose gestartet`, which is the Tauri shell (`67c0e2e^1:src-tauri/src/main.rs:537`). Line 32 is a rewrite `companion_backend::overlay_window` line 33 s after the Tauri start of line 30.
  - The binaries `%OUT%\build-33..36\lol-companion.exe` (Oct, ~15 MB, 43 "tauri" strings) lack the mutex. More July Tauri exes sit on the Desktop (`lol-companion (1|2|4).exe`).
  - Both generations share `%APPDATA%\dev.miche.lolcompanion`, the log file and `\\.\pipe\LoLCompanion.NativeOverlay.<SID>` (first-instance pipe, `native_overlay_bridge.rs:389`). Each brings its own tray.
- **Minimal fix.**
  - **Housekeeping, with the user's approval (deletion is consequential):** archive or remove the `build-33..36` folders and the Desktop Tauri exes.
  - **Code, optional:** `launch-latest.ps1` `Sync-LiveBuild` warns when `build-*` holds an exe without the `LoLCompanion.SingleInstance` marker, alongside the existing `companion-overlay.exe` warning at `:153-156`. No app change is needed for builds ≥37.

### D4. MEDIUM: overlay child failures are silent; crash loop is unbounded [P]
- **Evidence.**
  - `run_child` maps any child exit to `Ok(())` and drops the exit code (`host.rs:703-705`).
  - stdio is inherited from a GUI parent that has no handles, so the child's reasons are lost: `pipe connect failed` / `pipe session failed` at `cli.rs:697, 706`, and the glow → wgpu note.
  - `supervise` respawns forever at 1/2/5 s and `deaths` never resets (`host.rs:624-636`).
  - Effect: short-lived `lol-companion.exe` processes appear and vanish in Task Manager with nothing in the log. The pattern is visible on the Err path in the 12-02 log, lines 1-9: 6 failures at 1/2/5/5/5 s.
  - No log line records boot, PID, version or overlay spawn, so the logs cannot even show how many starts happened.
- **Minimal fix (`host.rs` `overlay`).**
  - `tracing::info!(pid, "overlay child started")`, and `warn!(?status, lived_ms, "overlay child exited")`.
  - Spawn with `.stderr(Stdio::piped())` and forward lines to `tracing::warn!`.
  - One boot line in `boot()`: version, exe path, PID, role.
  - Extract a pure `respawn_pause(deaths, lived) -> Option<Duration>`: reset after a child lived ≥60 s; give up (`None`, plus one `status` event) after e.g. 5 deaths under 10 s.
  - **Tests:** unit tests for `respawn_pause` in `tests/desktop_shell.rs`.

### D5. MEDIUM: the "one exe" is not self-contained [P]
- **Evidence.**
  - Runtime URLs `assets/brand-mark.svg` (`app.rs:245`, `titlebar.rs:53`), `assets/ranks/*.svg` (`champs/picker.rs:286`) and `assets/fonts/JetBrainsMono-*.ttf` (`assets/variants.css:7, 14`) are served from `<exe dir>\assets` (`dioxus-asset-resolver native.rs:52-58`). The CSS itself is embedded (`app.rs:40-50`).
  - Only `launch-latest -Sync` copies the folder.
  - `target\release` has none, and the CI artifact is the bare exe.
  - `Dioxus.toml` declares no bundle resources, so the installer likely misses them too **[INFERENCE]**.
- **Minimal fix.**
  - Serve these files from the binary with `dioxus::desktop::use_asset_handler("assets", …)` over an `include_bytes!` table. Registered handlers win over the filesystem (`dioxus-desktop protocol.rs:77-79`).
  - Then drop the assets copy from `launch-latest.ps1:157-172`.
  - **Test:** scan app sources and CSS for `assets/…` references and assert that each one is in the embedded table (`tests/desktop_shell.rs`).

### D6. MEDIUM-LOW: no PE resources (icon, version info) [P]
- **Evidence.**
  - A REA PE resource inventory of `%OUT%\lol-companion.exe` reports `resources: []` (coverage complete).
  - The build is a plain `cargo build --release` (`scripts/live-build.mjs:21`), not `dx bundle`.
  - Window, taskbar and tray therefore fall back to Dioxus' generic icon (`dioxus-desktop webview.rs:236-238`, `default_icon.rs:166-172`), and Explorer shows a generic exe.
  - Task Manager likely labels both processes "lol-companion.exe" because there is no FileDescription **[INFERENCE]**.
- **Minimal fix.**
  - **Dependency-free:** `WindowBuilder::with_window_icon(dioxus::desktop::icon_from_memory(include_bytes!("../icons/128x128.png")))`, pass the same icon to `init_tray_icon` (`main.rs:78`), and `set_tooltip("LoL Companion")`.
  - **Full:** a `build.rs` embedding `icons/icon.ico` as resource 32512 plus VERSIONINFO (FileDescription "LoL Companion"). This is a new build-dependency (`winresource` or `embed-resource`) and needs Michel's OK per CLAUDE.md.
  - **Test:** a `native-smoke` CI step asserting a non-empty RT_GROUP_ICON. The dependency-free part has no meaningful unit test beyond the smoke run.

### D7. LOW-MEDIUM: start failures are invisible [P]
- `boot().expect("backend start")` (`main.rs:52`) panics in a GUI-subsystem process, so there is no console and no dialog. Panics are not routed to tracing.
- A secondary start whose primary is hung or inside its ≤3 s quit gives up after 5 s and exits 0 (`host.rs:404-415`). The double-click then does nothing.
- **Fix.** `main.rs`: on `Err`, `tracing::error!` plus `MessageBoxW`. Add a `std::panic::set_hook` that logs to tracing. In the secondary path, log "show request not delivered".
- **Test:** manual/smoke only; the formatting of the error dialog text can be pure.

### D8. LOW: a stale build captures newer starts [P mechanism / INFERENCE impact]
- The mutex name is constant (`host.rs:353`). An older build that is still running, from a `build-N` folder, `target\release` or an autostart value pinned by `current_exe()` (`host.rs:543-548`), absorbs every later double-click of the new `%OUT%` exe as a "show".
- `launch-latest`'s locked-file replace throws while the live exe runs (`launch-latest.ps1:79-90`), so `live:build` fails then rather than silently diverging.
- **Fix.** The D4 boot line (version and exe path) gives the evidence. Optionally the secondary logs its own version and path before exiting. The pipe protocol stays the exact `show` match (`single_instance.rs:33-36`), so there is no security change.

### D9. LOW: overlay window decisions are logged for a window that does not exist [P]
- `overlay_window` logs `visible=true` while the sink is `NoShellWindow` (12-08 log). This misleads every in-game visibility diagnosis. It is fixed by D1; optionally add `renderer=` to the log line.

### D10. INFO: `WebView2Loader.dll` leftover and stale launcher text [P]
- The build-39 exe does not reference `WebView2Loader`. The DLL in `%OUT%` dates from 12-02 (build-37).
- `launch-latest.ps1:4` still calls it a "required sibling" and `:177-185` copies it when found. No runtime impact; trim the wording.

---

## 4. Suggested order

1. **D1:** restores the overlay for the default start; highest user impact.
2. **D2 + D6 (dependency-free part):** one tray icon, recognisable and removed on quit.
3. **D4 + D7:** make child failures and start failures visible in the log.
4. **D5:** a really self-contained exe.
5. **D3 / D8:** housekeeping with approval.

Gates after implementation: `cd crates/companion-app && cargo fmt --all && cargo clippy --all-targets --all-features -- -D warnings && cargo test`, `scripts/gates.sh rust`, `npm run verify` (the switch removal touches `tests/preview`), plus the Windows MSVC app clippy and tests job (`#[cfg(windows)]` code).
