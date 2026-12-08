# Context
Repo `C:\Users\miche\Desktop\Companion - Kopie` (LoL Companion, Rust, Windows 11, Git Bash). Read `CLAUDE.md` at the repo root first (crate map, conventions: English comments that explain why, no `unwrap()` outside deliberate init `expect`, errors as `Result<_, String>`).

The main process `lol-companion.exe` runs the backend in-process and spawns the overlay as a second process of the same exe (`lol-companion.exe overlay --pipe --host-pid <pid>`). Bug (blocker): `supervise` in `crates/companion-app/src/desktop/host.rs` (~line 611-636) asks `wait_for_native` (~639-661), which reads the stored pref `overlayRenderer_v1`; the user's store holds the Tauri-era value `"webview"`, so `supervise` returns and the overlay process is NEVER spawned — no overlay in game, nothing logged. Also: child exit codes and stderr are thrown away, the respawn loop never resets or stops, and a failed/slow storage init silently disables the overlay for the session.

Evidence to read before editing: `.scratch/overlay-regression/findings-process-topology.md` (sections D1, D4), `.scratch/overlay-regression/findings-rewrite-regressions.md` (R1, R2 and their fix proposals), `.scratch/overlay-regression/findings-overlay-visibility.md` (U1, U5).

# Rules
- Edit ONLY the Target files. If another file must change, do not edit it; say so in your final answer.
- Do NOT run cargo, npm, builds, tests, formatters or gates; do NOT launch the app; do NOT touch `CHANGELOG.md`/`README.md`; do NOT commit. A League client is running on this machine. The orchestrator compiles, formats and tests afterwards.
- You cannot compile, so read every API you call at its definition first. `host.rs` is `#[cfg(windows)]` (see `crates/companion-app/src/desktop/mod.rs`); pure decision functions live in non-cfg sibling modules so the Linux CI tests them.
- You may spawn agent `m4` as a read-only scout.

# Target
- `crates/companion-app/src/desktop/host.rs`
- NEW `crates/companion-app/src/desktop/overlay_child.rs` (pure, no `cfg`, no Win32)
- `crates/companion-app/tests/desktop_shell.rs` (add tests; keep existing ones)
- Do NOT edit `crates/companion-app/src/desktop/mod.rs` — the orchestrator adds `mod overlay_child;` and `pub use overlay_child::{…}` from the names you report. Inside `host.rs` refer to the helpers as `super::overlay_child::…`; in the test file as `lol_companion::desktop::<name>` following how that file already imports `restore_steps`/`close_action` (check the crate's lib name there).

# Change
1. `overlay_child.rs`: `pub fn overlay_process_wanted(env: Option<&str>) -> bool` — the value of the `COMPANION_OVERLAY` environment variable decides alone: missing, empty, `native` or any other value → `true`; only `off` (trimmed, ASCII case-insensitive) → `false`. The stored pref is no longer consulted.
2. `overlay_child.rs`: a pure respawn policy, e.g. `pub fn respawn_pause(quick_deaths: u32, lived: Duration) -> Option<Duration>` plus the constants it needs: a child that lived ≥ 60 s resets the death counter (pause = the current first-step pause); otherwise escalate along the pauses the loop uses today (read `host.rs` ~624-636 and keep that ladder); after 5 consecutive deaths that each lived < 10 s return `None` (give up). Shape the signature so the loop in `host.rs` stays simple and the counter reset is testable; document the contract in the doc comment.
3. `host.rs` `supervise`: call `overlay_process_wanted(std::env::var("COMPANION_OVERLAY").ok().as_deref())`; on `false` log `tracing::info!` that the overlay process is disabled by the environment and return. Otherwise always enter the respawn loop. Delete `wait_for_native` and the `overlayRenderer_v1` storage query completely. `host.rs` must no longer reference `overlayRenderer_v1`, `PrefKeys::OVERLAY_RENDERER_V1` or anything from `companion_core::overlay_cards::native` (that module is being deleted by another change). Check that nothing else in `host.rs` depended on storage being initialised before the child starts (the child's own `storage_initialize` call waits on the host).
4. `host.rs` `run_child` and the loop: log `tracing::info!(pid, "overlay child started")` after spawn/accept and `tracing::warn!(?status, lived_ms, "overlay child exited")` when it ends; spawn with `.stderr(Stdio::piped())` and forward every stderr line to the host log as `tracing::info!(target: "overlay_child", "{line}")` (a small reader task/thread that ends at EOF; it must not block the supervisor or leak after the child dies; keep the existing job-object / `--host-pid` handling intact). When `respawn_pause` gives up, log one `tracing::error!` saying the overlay process is not restarted until Companion is restarted.
5. Tests in `tests/desktop_shell.rs`: `overlay_process_wanted` for `None`, `""`, `"native"`, `"webview"`, `"off"`, `" OFF "`; `respawn_pause` ladder, reset after a long-lived child, give-up after 5 quick deaths. Tests must assert behaviour, not echo constants.

# Acceptance
- With `overlayRenderer_v1 = "webview"` in the store, or with storage init failing, a plain start still spawns the overlay child (decision no longer depends on storage).
- `COMPANION_OVERLAY=off` is the only opt-out and is logged.
- Child start, exit status + lifetime and child stderr lines appear in `companion.<date>.log`.
- No reference to the renderer pref remains in `host.rs`.
- Final answer: changed files with one line each, the exact public items of `overlay_child.rs` (names + signatures) for the re-export, tests added, anything you could not do or are unsure compiles.