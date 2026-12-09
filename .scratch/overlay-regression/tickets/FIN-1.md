# FIN-1 — Fix the final review findings (implementer: GPT 6.1 Sol; reviewer afterwards: Opus)

Review: `.scratch/overlay-regression/review-final.md` (read fully). Repo `C:\Users\miche\Desktop\Companion - Kopie`,
`CLAUDE.md` rules. Git Bash: `cargo +stable-x86_64-pc-windows-gnu ... -j 6` (paging file is small; never two cargo runs in
parallel). No app launch, no commits, no subagents.

## Do
1. **Major 1:** `tests/preview/next/overlay.spec.js:65-73` — restore the timers-row steps (`selectOption("always")` on the
   timers mode select and the key select `toBeDisabled()`), drop the wrong `toHaveCount(0)` check on the timers row. The
   item-diff "no mode select" check stays in `settings-previews.spec.js`. Verify by reading the spec flow end to end; the
   orchestrator runs Playwright.
2. **Key change in game (minor):** item diff is key-only — treat it as hold mode everywhere the mode is read for polling
   (`hold_keys.rs` / `overlay_cards::hold` / `scoreboard_probe::refresh_preferences` — find the single place where the
   polled-keys set is built and make itemdiff always "hold"), so a stored "always" can never drop its key from the poll.
   Test: stored `{mode:"always", key:"V"}` for itemdiff still polls `V`.
3. **Event spam (minor):** `scoreboard_probe::on_game_end` must publish the cleared state only once per game end (guard
   like the jungle tracker's "already cleared"); test that repeated calls publish once.
4. **Dead font family (minor):** remove the unused `LeagueSansRegular` family and its font loading.
5. **Dead view model (simplify):** if the old `item_diff/view.rs` view model only carries four raw values to the scoreboard
   renderer now, replace that use by passing the values directly and delete the dead parts plus their now-unused i18n
   keys (check every key with grep across crates/tests/tools before deleting; update the i18n key count golden
   `crates/companion-core/tests/golden/i18n.json` "dict-key-count" and anything else that pins it). If the removal is
   larger than ~150 deleted lines across >5 files or touches persistence, stop and report instead.
6. **`overlayBackground_v1` (leave):** do NOT remove its read — the background setting UI is the next ticket.
7. **`local_occlusion_regressions`:** must not read `.scratch`; either use committed fixtures under
   `crates/companion-core/tests/fixtures/scoreboard/` (copy the two needed frames there if small enough, < 3 MB each) or
   delete the test. No silently passing test.
8. **Jungle "active until" preview coverage:** add the select to the Playwright coverage the same way other selects in
   the jungle card are covered (find the jungle card in `tests/preview/**/*.spec.js` + `interaction-manifest.js`).
9. **CHANGELOG:** remove the stale "new reference pictures pending" lines; add one line that older builds reject a stored
   `activeUntilMinute` (downgrade note).

## Checks (until green, sequentially)
root: `test -p companion-core`, `test -p companion-backend --lib`, `test -p companion-overlay -- --test-threads=1`,
`clippy --all-targets --all-features -- -D warnings`; app (`cd crates/companion-app`): `test --lib --test overlay_ssr
--test overlay_chains`, `clippy --all-targets --all-features -- -D warnings`; `cargo fmt --all -- --check` in both
workspaces (format your files); `npm test`.

## Final answer
Per item: done / skipped (why), path:line; test result lines.
