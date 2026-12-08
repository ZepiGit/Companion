# Fix-up E — overlay process (review: `.scratch/overlay-regression/review-overlay-core.md`)
# Rules
- Repo `C:\Users\miche\Desktop\Companion - Kopie` (LoL Companion, Rust, Windows 11, Git Bash). Read `CLAUDE.md` at the repo root first (English comments that explain why, no stray `unwrap()`, no new dependencies).
- The working tree holds uncommitted fixes on top of commit `d4fb1e8`; this ticket corrects review findings in them. Read the named review file completely before editing; it carries path:line evidence and the concrete fix for every item.
- Edit ONLY the Target files. If another file must change, do not edit it; report it.
- Do NOT run cargo, npm, builds, tests, formatters or gates; do NOT launch anything (a League client is running on this machine); do NOT touch `CHANGELOG.md`/`README.md`; do NOT commit. Edit only; compilation, formatting and tests run centrally afterwards.
- Put every `#[cfg(test)] mod` at the END of its file (clippy `items_after_test_module` runs with `-D warnings`).
- You may spawn agent `m4` as a read-only scout.

- No rendered pixel may change; the goldens under `crates/companion-overlay/tests/*-snapshots/` are frozen.

# Target
- `crates/companion-overlay/src/store.rs`, `src/cli.rs`, `src/app.rs`, `src/selftest.rs`

# Change
1. **Failing test.** `store::snapshot_tests::frame_snapshot_shares_raw_and_immutable_controllers` (`store.rs` ~1523-1560) panics at `state.jungler.next_frame_ms(3505.0).expect("expiry starts a fade")` — `next_frame_ms` returns `None` for this fixture, the test never ran before it was committed to the tree. Find out from the jungler page code (`companion-core` jungler page / `crates/companion-overlay/src/jungler.rs`, and the existing tests in `crates/companion-overlay/tests/heatmap.rs` such as `a_fade_asks_for_at_most_30_frames_a_second_and_none_after_it`) what actually starts a fade and build the fixture from that, or — if a fade cannot be driven through the store in a unit test — reduce the test to what it must prove: a clone of the state taken after a store change shares the raw live payload and the immutable route/augment/loadscreen controllers (`Arc::ptr_eq`), and a new live event replaces the pointer. No `expect` on behaviour the fixture does not produce.
2. Move the `#[cfg(test)]` modules that sit mid-file to the end of their files: `cli.rs` ~65, `store.rs` ~1523, `app.rs` ~1940.
3. Order in `apply_live_window` (`cli.rs` ~671): the store must learn the new visibility BEFORE the window is shown (as before the change), so the first frame after a show is current; fix the now-wrong comment at ~974.
4. Paused while hidden: the jungler snapshot-request retry (and any other timer that produces a host request or speech rather than pixels) must keep running while the window is hidden — only repaints for *visual* reasons are gated on visibility. Wake for the retry's own deadline while a retry is pending; no periodic 30 Hz/250 ms wake-ups while hidden otherwise. Say in a comment which wake-ups remain while hidden and why.
5. Tests for the decisions that matter: showing the window requests exactly one repaint; losing the host (pipe EOF) wakes the loop; a pending snapshot retry still schedules a wake while hidden (pure decision functions, no window needed).
6. Self-test `focus.kept_on_show`: restore the previous foreground window when the check ends; report distinct skip reasons (`helper_not_foreground` vs. a missing window handle) instead of one label for every skip. A skip keeps the exit code green.

# Acceptance
- `cargo test -p companion-overlay` has no failing test because of item 1; clippy `-D warnings` has no `items_after_test_module`.
- Final answer: per item one line (fixed how), changed signatures, tests added, anything you are unsure compiles.
