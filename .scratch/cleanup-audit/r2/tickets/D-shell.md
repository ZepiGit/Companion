# Ticket D-shell

## Owned paths
- `crates/companion-backend/src/host.rs`
- `crates/companion-backend/src/overlay_windows.rs`
- `crates/companion-backend/src/inproc.rs`
- `crates/companion-app/src/desktop/host.rs`
- (plus the test modules inside these files; report any other file you would need)

## Context
LoL Companion is a Windows-only Rust desktop app (Dioxus main window, egui overlay process). Repo root = current working directory.
Crates in dependency order: `companion-core`, `companion-ipc`, `companion-backend`, `companion-win`, `companion-overlay`,
`companion-app` (own cargo workspace; also builds for wasm). Two cleanup rounds already landed; locate everything by symbol name.
The project owner decided this change explicitly; it is the only behavior change you may make.

## General rules (binding)
1. Edit only the files listed under "Owned paths" (plus new test code inside them). Other agents work on other files at the same
   time. If the change needs another file, stop at that boundary and report it under "Needs the orchestrator".
2. Never touch: IPC command/event names, payload JSON shapes, storage keys, SQLite `MIGRATIONS`, CLI flags, golden and snapshot
   files, the LCU write path, dependency manifests.
3. You MAY run, with `CARGO_TERM_COLOR=never` and `-j 6`: `cargo fmt -p companion-backend`, `cargo clippy -j 6 -p companion-backend -p companion-win --all-targets --all-features -- -D warnings`, `cargo test -j 6 -p companion-backend -p companion-win`, and inside `crates/companion-app`: `cargo fmt`, `cargo clippy -j 6 --all-targets -- -D warnings`, `cargo clippy -j 6 --lib --bins -- -D warnings`, `cargo test -j 6`. Nothing else (no release build, no Playwright, no git command that writes). Compile after every step of your plan and run the tests; all of them must pass at the end. Do not spawn other agents.
4. Comments are English and explain why; no ticket ids in code. Keep unrelated code untouched.
5. Remove what the change makes obsolete completely (helpers, imports, tests that test only removed code — list each deleted
   test by name with the reason). Never delete or weaken any other test.
6. Write `.scratch/cleanup-audit/r2/reports/D-shell.md` with: `## Analysis` (what you verified, with file:line evidence),
   `## Done`, `## Deleted tests`, `## New or changed tests`, `## Needs the orchestrator`, `## Risks`.

## Decision
Simplify the shell-window layer. Since the overlay is its own process, both production hosts hand the backend **no-op windows**:
the abstractions `OverlaySwitch`, `LoadscreenSwitch`, `NoShellWindow`, `NoWindow`/`NO_WINDOW` exist for a second (WebView)
renderer that no longer exists. Audit recommendation: first pull `probe_loading_target` / `primary_monitor` out into the `Host`
trait, then replace the switches by `Option<&NativeWindow>`; the pipe message format stays unchanged.

## This is the riskiest ticket of the round. Work in two phases.
**Phase 1 — analysis (write it into the report BEFORE editing):**
- All `impl Host` (expected: 3 — in-process backend, desktop host of the app, a test host) and what each returns for the window
  accessors. Every trait/struct/enum of the layer, every method of the switches, and for each method: who calls it, what it does
  for the native window, what it does for the no-op window.
- The exact sequence of window messages the backend sends to the overlay process at start, on gameflow changes, on move mode
  and on loadscreen enter/leave (`overlay_windows.rs`, `loadscreen_manager.rs`), including the **initial state of the first
  window message**. This sequence is the contract: it must be identical afterwards.
- Which tests pin the layer (`overlay_windows` unit tests, `host` tests, `loadscreen_manager`, app `overlay_chains`,
  `desktop_shell`) and which of them construct the no-op types.
- A step list of the refactoring with, per step, the proof that the message sequence does not change.
**Phase 2 — implementation, only for steps you could prove safe in phase 1:**
- Remove the no-op window types and the switch indirection where both production hosts pass no window; keep `NativeWindow` and
  everything the overlay process receives. Move `probe_loading_target` / `primary_monitor` into `Host` only if phase 1 shows
  they are the last users of the shell-window abstraction.
- Keep every log line, every state transition and every message. Tests that construct removed types are adapted to the new
  shape with the same assertions; never drop an assertion about a message or a state.
- If phase 1 shows that a part cannot be proven equivalent (for example the start state), leave that part untouched and say so.
  A partial, safe simplification is the expected outcome; an incomplete proof is not a reason to guess.
- `loadscreen_manager.rs`, `startup.rs`, `native_overlay_bridge.rs`, `companion-win`, `companion-overlay` and `companion-ipc`
  are NOT yours: if a signature there must change, stop that step and report it.
