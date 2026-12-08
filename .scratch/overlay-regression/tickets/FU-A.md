# Fix-up A — app shell (review: `.scratch/overlay-regression/review-app-shell.md`)
# Rules
- Repo `C:\Users\miche\Desktop\Companion - Kopie` (LoL Companion, Rust, Windows 11, Git Bash). Read `CLAUDE.md` at the repo root first (English comments that explain why, no stray `unwrap()`, no new dependencies).
- The working tree holds uncommitted fixes on top of commit `d4fb1e8`; this ticket corrects review findings in them. Read the named review file completely before editing; it carries path:line evidence and the concrete fix for every item.
- Edit ONLY the Target files. If another file must change, do not edit it; report it.
- Do NOT run cargo, npm, builds, tests, formatters or gates; do NOT launch anything (a League client is running on this machine); do NOT touch `CHANGELOG.md`/`README.md`; do NOT commit. Edit only; compilation, formatting and tests run centrally afterwards.
- Put every `#[cfg(test)] mod` at the END of its file (clippy `items_after_test_module` runs with `-D warnings`).
- You may spawn agent `m4` as a read-only scout.

# Target
- `crates/companion-app/src/main.rs`, `src/desktop/chrome.rs`, `src/desktop/window.rs`, `src/desktop/host.rs`, `src/desktop/overlay_child.rs`
- `crates/companion-app/Cargo.toml` (only the tokio feature below)
- `crates/companion-app/tests/desktop_quit.rs`, `tests/desktop_shell.rs`, `tests/overlay_ssr.rs`

# Change (every finding of the review, majors first)
1. **Major 1 — a failed boot must never block a smoke run.** `main.rs` ~57-76: show the message box only when the launch is not `--smoke` (the flag is already parsed at ~55); in smoke mode log the error, print it to stderr and exit 1. The `overlay` subcommand path must never reach a message box either.
2. **Major 2 — the quit order must be the code, not only a test.** `chrome::quit` (~43-62) iterates `quit_steps()` and executes each `QuitStep` in a `match`, exactly like `show_window` iterates `restore_steps()`. Rewrite `tests/desktop_quit.rs` so it would fail if the order regressed in a way that matters (window hidden first; tray removed and overlay ended before the flush; exit last; each step exactly once) instead of comparing the list with itself.
3. **Major 3 — no overlay respawn after quit.** `host.rs` ~610-646: `end()` (reached via `end_overlay()`) sets a stop flag that the respawn loop checks after each child exit and after each pause, and that blocks any further spawn; a child that is spawned concurrently with `end()` is killed. Put the decision into the pure policy in `overlay_child.rs` if that keeps it testable (e.g. a `stopping` input that yields "do not respawn") and test it in `tests/desktop_shell.rs`.
4. Minor — stderr reader (`host.rs` ~676-690): read raw lines and convert lossily so non-UTF-8 output cannot end the reader; after the child has exited give the reader a short bounded time to reach EOF (~745) instead of waiting forever, so an inherited pipe handle cannot block the respawn.
5. Minor — declare the tokio `io-util` feature the reader uses in `Cargo.toml` (~75).
6. Minor — `boot_failure_text` (`window.rs` ~67-69) is German-only and runs before any language is known: make it two short lines, English first, German second, error text after them; keep the test meaningful.
7. Minor — remove the dead `overlay-renderer` skip in the test helper `tests/overlay_ssr.rs` ~446-450.
8. Minor — a second start whose show request is not delivered exits silently (`host.rs` ~58-61 / ~404-415): log one `tracing::warn!` saying the running instance did not answer.

# Acceptance
- `lol-companion.exe --smoke` with a failing boot exits 1 without any window; a normal failing start shows the box.
- After "Beenden" no new overlay process is spawned, on any timing.
- Final answer: per review finding one line (fixed how / not fixed why), changed files, tests added, anything you are unsure compiles.
