# Fix-up C — foreground gate / fullscreen hint (review: `.scratch/overlay-regression/review-backend-win.md`, section ticket C)
# Rules
- Repo `C:\Users\miche\Desktop\Companion - Kopie` (LoL Companion, Rust, Windows 11, Git Bash). Read `CLAUDE.md` at the repo root first (English comments that explain why, no stray `unwrap()`, no new dependencies).
- The working tree holds uncommitted fixes on top of commit `d4fb1e8`; this ticket corrects review findings in them. Read the named review file completely before editing; it carries path:line evidence and the concrete fix for every item.
- Edit ONLY the Target files. If another file must change, do not edit it; report it.
- Do NOT run cargo, npm, builds, tests, formatters or gates; do NOT launch anything (a League client is running on this machine); do NOT touch `CHANGELOG.md`/`README.md`; do NOT commit. Edit only; compilation, formatting and tests run centrally afterwards.
- Put every `#[cfg(test)] mod` at the END of its file (clippy `items_after_test_module` runs with `-D warnings`).
- You may spawn agent `m4` as a read-only scout.

- Boundary: strictly read-only towards the game; only our own overlay windows, window/focus probes and reading `game.cfg`.

# Target
- `crates/companion-win/src/win_overlay.rs`
- `crates/companion-backend/src/overlay_windows.rs`
- `crates/companion-backend/src/overlay_window.rs`

# Change (every ticket-C finding of the review, major first)
1. **Major M1 — never rewrite the child's window style from the host.** `win_overlay.rs` ~281-301: now that `NativeWindow::hwnd()` returns the child's real window, `harden_overlay_window` / `reassert_hardening` read-modify-write the child's `GWL_EXSTYLE` from another process about once a second and race the child's own style applier (click-through can be lost or restored at the wrong time). The overlay process owns its styles: skip every host-side style/z-order *write* for native child windows and keep the handle only for read-only probes (z-order reachability for the fullscreen hint, foreground owner). State the invariant in a comment and cover the decision with an un-gated unit test (e.g. a pure "may the host harden this window" function).
2. Minor — `game.cfg`: do not read the file on the hook/UI thread once a second. Read it at most once per game (or cache it with the game session and refresh only on a League foreground change at a bounded rate), and stop the per-read "Using cached config" log line from repeating.
3. Minor — hint precedence and clearing: a stale `WindowMode == 0` must not outrank a positive live signal that the overlay IS reachable in z-order while League is foreground; and the hint must be cleared again when the signals say borderless (publish the cleared state, log the change). Extend the pure three-signal function and its tests accordingly.
4. Minor — an overlay child window in the foreground counts as "League still in front" only while League's game window exists and is not minimised; otherwise treat it as `Other` (hide). Unit-test the pure decision.
5. Minor — the child window lookup rescans all top-level windows on every miss: throttle misses (e.g. one enumeration per 500 ms) so a child that has not created its windows yet is not enumerated on a hot path.
6. Minor — the new log lines follow the German wording of their neighbours (`Overlay-Fensterentscheidung …`): rename the two English ones consistently (structured fields stay English identifiers).
7. Add the tests the review lists as missing for ticket C.

# Acceptance
- No host-side `SetWindowLong*`/`SetWindowPos` targets a window of the overlay child process.
- Final answer: per review finding one line (fixed how / not fixed why), changed signatures, tests added, anything you are unsure compiles.
