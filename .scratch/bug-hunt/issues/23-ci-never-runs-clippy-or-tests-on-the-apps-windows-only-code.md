# 23 — CI never runs clippy or tests on the app's Windows-only code
Status: resolved
Severity: medium
Kind: contract (CI gap)
Confidence: confirmed (traced)
Slice: JsTooling
Type: task

- Location: .github/workflows/verify.yml:54-63 and 140-150; crates/companion-app/src/state.rs:35-38; crates/companion-app/src/desktop/mod.rs:24-35
- What: On Windows `AppBackend = DesktopBackend`; on every other target it is `StubBackend`. The `windows` job runs clippy and tests for the root workspace only, and companion-app is excluded from it. `linux-core` runs the app's clippy and tests on Linux, so `#[cfg(windows)]` modules (`desktop::backend`, `host` (870 lines, overlay supervision), `chrome`, `smoke`, and the cfg branches in `settings/app.rs` and `titlebar.rs`) are never compiled there. `native-smoke` only runs `cargo build` without `-D warnings`. Clippy on that code exists only in the local `gates.sh win` (GNU triple). CLAUDE.md:180 says the desk build has "den Windows-CI-Lauf".
- Trigger: A new clippy lint or warning in `host.rs` / `DesktopBackend` gets through CI green. The production backend adapter has no CI unit coverage.
- Fix sketch: In `native-smoke` (or `windows`), add `cargo clippy --locked --target x86_64-pc-windows-msvc --all-targets -- -D warnings` and `cargo test --locked` from `crates/companion-app`.

## Comments

- 2026-12-03 — fixed: New CI job windows-app: clippy -D warnings + cargo test for x86_64-pc-windows-msvc (not yet run on CI).
