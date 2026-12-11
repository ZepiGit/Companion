## Findings

**BLOCKER 1: the pet-card search fix breaks a registered Playwright spec.** `tests/preview/next/settings.spec.js:88-89` (the spec is registered `"all"` in `next-parity.json:6`)
- **What changed:** `fix(app)` c4133e2 makes `appearance::card_texts` return two entries instead of one (`crates/companion-app/src/settings/appearance.rs:18-48`). The motion card is the first, the pet card the second.
- **Why it fails:** `filter_cards` takes `total = hidden.len()` (`companion-core/src/settings_model.rs:153`). The query "animations" still hits only the motion card; `reduce_label` cuts "no walking animation" off on purpose. So the status line now reads "1 of 2 cards match".
- **The spec, unchanged in the range:** `await search.fill("animations"); await expect(status).toHaveText("1 of 1 cards match");`
- The Rust SSR test was updated (`tests/settings_ssr.rs`: `rendered.len() + 1`), the browser spec was not. The Playwright run was on an earlier commit, so it never saw this.
- **Fix:** change the expectation to `"1 of 2 cards match"` and run `scripts/gates.sh next`.

**BLOCKER 2: an added CSS rule changes a frozen screenshot that was not regenerated.** `crates/companion-app/assets/overlay-cards.css:154`
- **What changed:** the new rule `#overlay-card-grid .overlay-card-illustration .preview-muted { fill: none; stroke: var(--muted); stroke-width: 1; }` gives a stroke to the two `<line>` shapes of the ItemDiff illustration (`companion-core/src/overlay_cards/illustration.rs:365,369`).
- **Before:** these lines had no stroke from any rule. The illustration SVG carries no colour attributes (`settings/overlay/illustration.rs:33,64`), so the lines were invisible. Now two grey lines are drawn.
- **Where it shows:** the illustration sits inside `#overlay-cards-host`. `settings-previews.spec.js:168` compares that element exactly against `settings-graphics-1080/1568-…-linux.png`.
- **The baselines:** `git diff --stat df0f4d3..c4133e2 -- '*.png'` is empty, so no baseline was updated.
- **Possibly also affected (not verified):** the `--bg3`→`--bg-3` change at `style.css:2115` changes the disabled `.hk-chip` background. The hotkey diagram is in `#overlay-globals`, inside the same host. It only matters if the chips are disabled in the `dashboard` scenario.
- **Fix:** regenerate both `settings-graphics` baselines on purpose and prove them stable with a second run (CLAUDE.md rule 3).

**MINOR 3: the spec layer still mentions removed web hooks.**
- `tests/preview/profile-repair.spec.js:23` still assigns `profileView = …`. Its declaration `window.profileView = "none"` is gone from `profile/web_hooks.rs`. In page sloppy mode this just creates a global; nothing reads it, so it is harmless.
- `tests/preview/next/profile.spec.js:11` still lists `profileView` among the published globals.
- **Fix:** drop the assignment and the stale comment.

**MINOR 4: DOM attributes were removed and core now computes values nobody reads.**
- **Removed:** `data-data-state` (on `#rec-starter`, `#rec-completed`, `#rec-skills`, spells, variants), `data-selected-core`, `data-team-id`, `data-unknown-team`, `data-i18n` (on `.match-badge` and the gold-curve title), the `shard-dot on` modifier, `md-champbtn`, `lv-state`, `lv-team--own`, `builds-order-card`, `tier-table-col-tier`, `tier-table-champ`, `seg-icon-svg`, `#patch-pill` and `data-tauri-drag-region`.
- **Checked:** none of these is read by CSS, a spec, a tool or an eval script. The UI looks the same.
- **Side effect:** `rec_model::Sticky::data_state` and `selected_core` (pinned by the rec_model golden) are still computed in core but no longer rendered.
- **Fix:** none needed; just note that core still computes them.

**MINOR 5: behaviour changes outside the decided list in scripts and the test harness.**
- `scripts/launch-latest.ps1:134-142`: the `"0.2.0"` version fallback is gone; an unreadable manifest now throws.
- The dx search root is now `target\dx\lol-companion\…`. This is correct: the Cargo bin is `lol-companion`, matching `next-build.mjs`.
- `scripts/gates.sh:50`: `cargo audit` now ignores RUSTSEC-2025-0057, RUSTSEC-2024-0436 and RUSTSEC-2024-0370. This matches `deny.toml:33-35` but makes the gate less strict.
- `live-suite.fixture.js:116` now also stubs `cdn.communitydragon.org` images.
- All defensible; please confirm they are intended.

**MINOR 6: test inputs and titles changed, not just moved.**
- `profile/history/ssr_tests.rs` (`a_missing_board_in_a_rune_mode_says_so`) now seeds `gameName`/`tagLine` through `preview_own()`.
- `collection.spec.js` ("a pool without games…") replaces `openPool(page).catch(() => {})` with an inline boot. This is stricter.
- Six spec titles were renamed. Each body is unchanged and the new title matches what the body checks. No title appears in `next-parity.json` or the docs.

## Checked and fine
- **`write_queue.rs`:** the merged `finish_taken` keeps the order settle, then record failure, then count/wake. The drop path still settles with `ABANDONED` under `catch_unwind`. The key is read from the ticket still in hand. The `will_wake` dedupe is safe because `note_settled` wakes every waiter.
- **`state.rs` typed write args:** `StorageSetArgs` / `StorageRemoveArgs` / `StorageInitializeArgs::default()` are camelCase and serialize to exactly the old JSON.
- **`state.rs` boot snapshot:** boot now reports `Failed` on a non-map snapshot (declared fix). The store state is identical, and the preview and standalone mocks seed only strings.
- **`desktop/host.rs`:**
  - The job guard closes the handle on every early return, exactly as the manual closes did.
  - The allowlist has the same 16 names, and `CommandName::from_str` matches exactly. Every input that was refused before is refused now with the same text, "command not available to the overlay". The old "unknown command" branch was unreachable.
  - The Win32 probe moved verbatim to `DesktopHost`.
  - `primary_monitor` equals the old `shell(None).or(native)`.
  - `wide_nul_terminated` produces the same bytes as `encode_wide` for these `&str` constants.
- **`router.rs`:** the gear path is identical to df0f4d3. `RailSvg` has the same attributes. The new `tab-{name}-btn` ids are unique and referenced nowhere. `focus_selector` produces the same selector.
- **`builds/escape.rs` on the generic bridge:** same hook order, same slot `__companionProRowEscape`, same id-guarded teardown, same `await finished`. Its `{ signal }` comes from the frame.
- **Extracted components:** `ItemSection`, `MatchupColumn` (detail and live), `WrGames`, `PreviewFigure` (including the " — " separator), `BlockHead`, `ActionButton`/`HotkeySelect`, `WindowControl` and `SeasonStripe` all render markup identical to before.
- **`tier_lists.rs` `use_memo`:** the output is unchanged, and `roving_next` and `replace_tokens` behave the same for every real input.
- **CSS rules removed as shadowed:** I checked each one by specificity and order (style → themes → variants → profile → terminal → draft). Each is either overridden later at equal or higher specificity, or targets a selector that is never rendered. This covers `.row`, `.live-rec`, `.live-source`, `#live-card` as a direct child, the `.loadout-split` container query (`.champion-loadout` is flex in the fixed terminal theme), the mayhem tier badges, `.t-*`, the rune/badge/tab terminal rules, history-bar, inner-tabs, `.draft-lane-role`, `.card` and image-rendering. The corner-gradient literal is byte-identical, and the moved `.match-row` transition is unaffected.
- **Removed web hooks:** `I18N.getLang`, `jungleUi.refresh` and `__companionWriteInstalled` have no remaining reader. The 47 deleted i18n keys have no literal reader; the dynamic `jungle.status.{status}` keys still exist for every status the backend sets.
- **`tests/preview` helper migration:** the shared helpers (`openPet`, `profilePage`, `openProfilePage`, `overrideCommands`, `setMode`, `bootedApp`, `expectStableScreenshot` with `extraCss`, `createBuild`, `openPatchedPage`) have bodies equal to the old locals. Dialog handler counts match per test, and no assertion was lost (several got stricter).
- **Mock branches:** the removed mock branches and hooks (`dataset.preview`, `replayGap`, `relic.state`, `jungle`, `standaloneRuntime`, the overlay localStorage, the `setProperty` shim, the four foreign profiles) are unreferenced.
- **Docs:** the `COMPANION_NATIVE_BRIDGE` statement matches `startup.rs:89-90,138` (exactly `"1"`, one log line). The `championId` statement matches `trends.rs:225-229`. `scoreboard-geometry` exists, and `docs/MEASURING.md` exists.

## Verdict
**CHANGES_REQUIRED**:
1. Update `tests/preview/next/settings.spec.js:89` to `"1 of 2 cards match"`.
2. Regenerate the `settings-graphics-1080/1568` baselines and confirm with a second run.
3. Then run `npm run verify` / `scripts/gates.sh next` on c4133e2 itself.

I did not run anything, so both blockers are inferred from the code, not observed. I did not check the screenshot changes pixel by pixel, nor whether the `.hk-chip` chips are disabled in the dashboard scenario. I also did not check `docs/APP_TESTS.md` and `docs/mapping/*` line by line, beyond confirming no deleted test name remains.

One process note: during the i18n-key check I briefly wrote and then deleted a scratch file (`gone.tmp`) in the repo root. Nothing tracked was touched.