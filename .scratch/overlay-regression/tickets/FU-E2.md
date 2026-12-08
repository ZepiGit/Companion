# Fix-up E2 — overlay process: hidden retry wake and four failing tests

# Rules
- Repo `C:\Users\miche\Desktop\Companion - Kopie` (LoL Companion, Rust, egui overlay process `crates/companion-overlay`, Windows 11, Git Bash). Read `CLAUDE.md` at the repo root first (English comments that explain why, no stray `unwrap()`, no new dependencies).
- The working tree holds uncommitted fixes on top of commit `d4fb1e8`. Read `.scratch/overlay-regression/rereview-backend-overlay.md` completely (finding N1 and the status table for the overlay-core items) before editing.
- Edit ONLY the Target files. If another file must change, do not edit it; report it.
- This ticket MAY run exactly these scoped commands to prove its work (nothing else — no formatter, no clippy, no other crate, no app launch, no self-test; a League client is running): 
  `cargo +stable-x86_64-pc-windows-gnu test -p companion-overlay --lib -- --test-threads=1`
  The `+stable-x86_64-pc-windows-gnu` toolchain selector is mandatory in this shell. Do not run it while you are still editing; run it when you think you are done, fix, repeat until green.
- No rendered pixel may change (goldens under `crates/companion-overlay/tests/*-snapshots/` are frozen). Every `#[cfg(test)] mod` stays at the END of its file. Do NOT touch `CHANGELOG.md`/`README.md`; do NOT commit.
- You may spawn agent `m4` as a read-only scout.

# Target
- `crates/companion-overlay/src/store.rs`
- `crates/companion-overlay/src/app.rs`

# Facts from the central test run (`cargo test -p companion-overlay -- --test-threads=1`: 941 passed, 4 failed, all in the lib)
1. `app::repaint_tests::hidden_snapshot_retry_wakes_only_at_its_deadline` — `app.rs:1983`: `assertion left == right failed, left: 18446744073709551615.999999999s (Duration::MAX), right: 5.001s`.
2. `store::snapshot_tests::failed_snapshot_schedules_a_hidden_retry_wake`, `store::snapshot_tests::host_eof_wakes_a_hidden_window`, `store::snapshot_tests::showing_the_window_requests_exactly_one_repaint` — all three panic inside `epaint-0.37.0/src/textures.rs:337`: `Dropped TexturesDelta with 1 unapplied deltas. Deltas need to be handled.` — the tests run an `egui::Context` frame and drop its output without taking the textures delta.

# Change
1. **N1 (major) — the hidden snapshot-retry wake never fires.** `store.rs`: `jungler_retry_ms` (~433) is only ever set to `None` (~504, ~770), so `jungler_retry_wake` always returns `None` and a hidden overlay never wakes for a pending snapshot retry. Derive the wake from the jungler page's own retry timer (the source of truth for "a snapshot request must be retried at T") and request it where a snapshot attempt fails (`commit_jungler_snapshot`), instead of mirroring it in a field that nobody sets — delete the field if it becomes redundant. Hard requirement: a deadline that is already in the past must not produce a repaint/wake on every frame while hidden (no busy loop next to the game): once the deadline is reached the retry runs and the wake is gone until the page schedules the next one.
2. **The four failing tests.** Make them pass by testing the decision, not by weakening it: for (1) find out why the scheduled wake is `Duration::MAX` (consequence of N1) and assert the real deadline; for the three egui tests either drive the context the way the existing tests in this crate do (look at how other lib tests or `tests/` harnesses run a frame and consume `FullOutput`, e.g. via `egui_kittest`/`Harness` if that is what the crate uses) or restructure so the repaint request is observed without dropping an unconsumed `TexturesDelta` (e.g. `ctx.request_repaint` callback counter with `ctx.run` output handled properly). Do not delete a test unless its decision is covered by another one — say which.
3. Re-check after your change: with the window hidden there are no periodic visual wake-ups (pulse/fade/idle), only deadline-based ones (snapshot retry, bridge expiry), and each fires once.

# Acceptance
- `cargo +stable-x86_64-pc-windows-gnu test -p companion-overlay --lib -- --test-threads=1` is green; paste the final `test result:` line.
- Final answer: what `jungler_retry_wake` now derives from (path:line), how a past deadline is handled, per failing test what was wrong and how it is fixed, changed signatures.
