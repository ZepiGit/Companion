# Fix-up D — capture lifecycle (review: `.scratch/overlay-regression/review-backend-win.md`, section ticket D)
# Rules
- Repo `C:\Users\miche\Desktop\Companion - Kopie` (LoL Companion, Rust, Windows 11, Git Bash). Read `CLAUDE.md` at the repo root first (English comments that explain why, no stray `unwrap()`, no new dependencies).
- The working tree holds uncommitted fixes on top of commit `d4fb1e8`; this ticket corrects review findings in them. Read the named review file completely before editing; it carries path:line evidence and the concrete fix for every item.
- Edit ONLY the Target files. If another file must change, do not edit it; report it.
- Do NOT run cargo, npm, builds, tests, formatters or gates; do NOT launch anything (a League client is running on this machine); do NOT touch `CHANGELOG.md`/`README.md`; do NOT commit. Edit only; compilation, formatting and tests run centrally afterwards.
- Put every `#[cfg(test)] mod` at the END of its file (clippy `items_after_test_module` runs with `-D warnings`).
- You may spawn agent `m4` as a read-only scout.

- Boundary: screen capture of the game window stays the only access to the game; do not change detection results, the 6 Hz cadence or the minimap region.

# Target
- `crates/companion-backend/src/jungle_tracker.rs`
- `crates/companion-backend/src/augment_capture.rs`
- `crates/companion-backend/src/augment_overlay.rs`

# Change (every ticket-D finding of the review, major first)
1. **Major M2 — a stalled session must recover.** `jungle_tracker.rs` ~1659, ~1715: with the 10 s foreground grace a kept session that stops delivering frames returns `Ok(false)` forever, so nothing backs off or rebuilds and the status still says capturing. Add a frame watchdog to the pure `CaptureLifecycle`: while the game is foreground and a session is active, no new frame for 3.5 s counts as a failure (drop, then the normal backoff ladder, logged with its reason). The watchdog clock must not run during the grace period (no frames are read then) and restarts when foreground returns. Unit-test: stall while foreground → Drop + backoff + Start; no false trigger during grace; a frame resets it.
2. Minor — a successful frame must not reset the backoff before later errors of the same tick are known: reset only when the whole tick succeeded, so a persistent post-frame error cannot rebuild the session once a second. Unit-test.
3. Minor — treat `DXGI_ERROR_DEVICE_HUNG` (and any other "device is gone" code the review names) like device removed/reset: the cached D3D11 device is discarded and recreated.
4. Minor — the augment start-failure warning repeats details `augment_capture` already puts into the error: log each fact once.
5. Add the tests the review lists as missing for ticket D, including a failure during the grace period.

# Acceptance
- A session that silently stops delivering frames is rebuilt within ~3.5 s + backoff while League is foreground, and the log says why.
- Final answer: per review finding one line (fixed how / not fixed why), changed signatures, tests added, anything you are unsure compiles.
