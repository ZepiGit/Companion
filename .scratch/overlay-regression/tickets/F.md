# Context
Repo `C:\Users\miche\Desktop\Companion - Kopie` (LoL Companion, Rust, Dioxus 0.7 desktop, Windows 11, Git Bash). Read `CLAUDE.md` at the repo root first (conventions: English comments explaining why, no `unwrap()` outside deliberate init `expect`).

User report: "since the Rust rewrite Companion seems to consist of several instances". Diagnosis (read completely before editing): `.scratch/overlay-regression/findings-process-topology.md`, sections D2, D6 (dependency-free part only), D7 and the inventory at the top.
- D2: `chrome::quit` (`crates/companion-app/src/desktop/chrome.rs` ~43-53) runs `shutdown().await; std::process::exit(0)` on a tokio worker. The tray icon lives in the Dioxus context (created at `crates/companion-app/src/main.rs` ~78) and is only removed by `Drop` (`Shell_NotifyIconW(NIM_DELETE)`), which `process::exit` skips — every quit leaves a ghost tray icon until the mouse passes over it. The window also stays visible for up to 3 s. The backend already has the ordered contract `startup::quit_sequence` / `hide_overlays_for_exit` (`crates/companion-backend/src/startup.rs` ~276-297), but only tests call it.
- D6: window, taskbar and tray fall back to the generic Dioxus icon and the tray has no tooltip (`init_tray_icon(menu, None)`), so leftovers look like unknown instances. Icons exist in `crates/companion-app/icons/` (`32x32.png`, `128x128.png`, `icon.ico`).
- D7: `boot().expect("backend start")` (`main.rs` ~52) panics in a GUI-subsystem process — no console, no dialog, no log; panics are not routed to the log; a second start whose show request is not delivered exits 0 silently (`host.rs` ~404-415, read-only for you).

# Rules
- Edit ONLY the Target files. If another file must change, do not edit it; report it. In particular do NOT edit `crates/companion-app/src/desktop/host.rs` or `crates/companion-app/src/desktop/mod.rs` (other changes own them) — report the exact `pub use` lines `mod.rs` needs for your new pure items; the orchestrator adds them.
- Do NOT run cargo, npm, builds, tests, formatters or gates; do NOT launch the app (a League client is running); do NOT touch `CHANGELOG.md`/`README.md`; do NOT commit. The orchestrator compiles, formats and tests afterwards.
- You cannot compile: read every dioxus-desktop / tray-icon / tao API you call in the versions pinned in `crates/companion-app/Cargo.lock` (sources under `~/.cargo/registry/src/`). No new dependencies. If `MessageBoxW` needs a feature of the already-present `windows` crate, you may add that feature in `crates/companion-app/Cargo.toml` (report it); check first whether `crates/companion-win` already exposes something usable.
- `chrome.rs`, `tray.rs` and `main.rs`'s desktop parts are Windows-only; pure decisions belong in the un-gated `desktop/window.rs` next to `restore_steps`/`close_action` so the Linux CI tests them. `main.rs` also builds for wasm — keep its `cfg` structure. The early `overlay` subcommand dispatch in `main.rs` (before single-instance/backend/Dioxus) must stay first and untouched in behaviour.
- You may spawn agent `m4` as a read-only scout.

# Target
- `crates/companion-app/src/desktop/chrome.rs`
- `crates/companion-app/src/desktop/tray.rs`
- `crates/companion-app/src/desktop/window.rs`
- `crates/companion-app/src/main.rs`
- NEW `crates/companion-app/tests/desktop_quit.rs`

# Change
1. **Ordered quit (D2).** In `window.rs` add the pure order, mirroring `restore_steps()`: `pub enum QuitStep { HideWindow, RemoveTray, EndOverlay, Flush, Exit }` and `pub fn quit_steps() -> [QuitStep; 5]`. `chrome::quit` executes exactly these steps: while still on the Dioxus thread hide the main window and remove the tray icon (obtain the tray from the Dioxus context — the report names `dioxus::desktop::trayicon::DioxusTray` and `set_visible(false)`; verify against the pinned source and choose the call that really issues `NIM_DELETE`), end the overlay child (`host::end_overlay()`), then run the backend's `startup::quit_sequence(...)` with `hide_overlays_for_exit` and the existing cache flush, and only then `std::process::exit(0)`. All quit entry points (tray menu "Beenden", window close when not minimizing to tray, any other caller of `quit`) must go through it. Closing to tray (`minimizeTray_v1 = "1"`) is unchanged.
2. **Identity (D6, dependency-free).** Give the main window and the tray the app icon from `crates/companion-app/icons/` via `include_bytes!` (check which helper the pinned dioxus-desktop offers, e.g. `icon_from_memory`, and what format it expects) and set the tray tooltip to `LoL Companion`. No build script, no resource compiler.
3. **Visible start failures (D7).** In `main.rs`: replace `boot().expect(...)` by handling the error — `tracing::error!` if logging is up, then a native message box (`MessageBoxW`, title `LoL Companion`, the error text) and a non-zero exit code. Install a `std::panic::set_hook` early on the desktop path that writes the panic (message + location) to the log via `tracing::error!` and then calls the previous hook. After a successful boot log one info line with version (`env!("CARGO_PKG_VERSION")`), exe path and pid. Put the message-box text formatting into a pure function in `window.rs` (e.g. `pub fn boot_failure_text(error: &str) -> String`) so it is testable.
4. **Tests** in `tests/desktop_quit.rs` (import the items the same way `tests/desktop_shell.rs` imports `restore_steps`): the quit order (tray removal and overlay end happen before flush, exit is last, window hidden first) and `boot_failure_text` (contains the error, is non-empty for an empty error).

# Acceptance
- After "Beenden" no tray icon of the process remains and the window disappears immediately; the overlay child is ended before the flush.
- Window, taskbar and tray show the Companion icon; the tray tooltip reads `LoL Companion`.
- A failing `boot()` produces a log line and a message box instead of a silent exit; panics reach the log.
- Final answer: changed files with one line each; the exact `pub use window::{…}` additions for `desktop/mod.rs`; any `Cargo.toml` feature you added; tests added; anything you are unsure compiles.