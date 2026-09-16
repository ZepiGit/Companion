# ARAM-Mayhem build variants handoff

## Scope and acceptance criteria

Implement `local://lolcompanion-aram-mayhem-build-variants-plan.md`:

- Mayhem requests op.gg's `aram_mayhem_classic` item endpoint rather than regular ARAM data, and labels a regular-ARAM fallback.
- Core-item permutations merge their games, wins, pick rate, and ordering count before up to four differentiated build choices are returned.
- Mayhem build cards use unique profiles derived from Data Dragon item tags, retain per-build statistics, and fall back to numbered names.
- Preview and contract tests prove four labeled Mayhem variants without order arrows.

## Design and implementation decisions

- `distinct_item_builds` canonicalizes item IDs for grouping, retains the highest-play ordering for display, then re-sorts selected alternatives by aggregate games. It selects more disjoint candidates before relaxing overlap only enough to surface thin-data alternatives.
- `opgg_mode_url` centralizes the asymmetric ARAM/Arena/Mayhem endpoints. A Mayhem fetch that has no sample retries ARAM, returns `fallbackMode: "ARAM"`, and restores the requested `MAYHEM` position; a second failure preserves the original Mayhem error.
- `LolData.buildProfileKeys` scores the approved eight Data Dragon profiles (`ap`, `ad`, `crit`, `attackspeed`, `tank`, `sustain`, `pen`, `haste`) in precedence order, excludes SpellDamage-tagged items from AD, and assigns each profile at most once. Missing item metadata yields numbered builds.
- The LCU reports Mayhem champion select as ARAM, so the frontend preserves `MAYHEM` when the explicit UI mode is Mayhem; otherwise a delayed champion-select replay silently reverted the mode request to ARAM.
- Removed two malformed duplicate suffixes in `recommendations.rs` and `mock-bootstrap.js` that made Rust and JavaScript unparsable; their preceding complete module/IIFE bodies were retained.

## Files

- `src-tauri/src/recommendations.rs`
- `src-tauri/src/fixtures/opgg_aram_mayhem.json`
- `ui/main.js`
- `ui/shared.js`
- `ui/i18n.js`
- `tools/preview/mock-bootstrap.js`
- `tests/preview/champ-detail.spec.js`
- `ui/tests/shared.test.mjs`
- `ui/tests/feature-regressions.test.mjs`
- `.agents/TASKS.md`

## Verification evidence

- RED: `CI= VITE_PORT=5201 npx playwright test --grep "Alt-Modi ersetzen Runen"` failed before implementation with `Expected: 4`, `Received: 2`.
- Focused frontend contracts: `node --test ui/tests/shared.test.mjs ui/tests/feature-regressions.test.mjs` — 79 passing.
- Focused backend contracts after review repair: `cargo +stable-x86_64-pc-windows-gnu test recommendations::tests` — 30 passing, 11 ignored.
- Browser regression after review repair: `CI= VITE_PORT=5209 npx playwright test --grep "Alt-Modi ersetzen Runen"` — 1 passing.
- Full frontend gate after review repair: `CI= npm run verify` — 55 Playwright tests passing; JavaScript syntax and HMR gates completed.
- Full Rust gate after review repair: `cargo fmt --all && cargo +stable-x86_64-pc-windows-gnu check && cargo +stable-x86_64-pc-windows-gnu clippy --all-targets --all-features -- -D warnings && cargo +stable-x86_64-pc-windows-gnu test --all-targets --all-features && cargo fmt --all -- --check` — 217 tests passing, 12 ignored.
- Two independent scoped reviews found the initial aggregation and normalization defects; their required repairs are included and retested.
- `graphify update .` completed after review repair: 7,047 nodes and 12,205 edges.

## Review checklist

1. Confirm `opgg_mode_url("MAYHEM", "olaf", "emerald_plus", "GLOBAL")` uses `aram_mayhem_classic`.
2. Confirm the Mayhem fixture's first three reordered Hydra builds aggregate to 242 games, 139 wins, and `orderings: 3`.
3. Run the focused Playwright assertion above and verify `Sustain`, `AD`, `Tank`, `Build 4` with no `.arrow` elements.
4. Run the listed frontend and Rust gates before integration.
