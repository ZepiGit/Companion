# C-app-03 report

Counts: DONE 17, ALREADY 7, FALSE 6, DUP 98, RULE 11, CROSS 8, BUG 1, NOCHANGE 13.

## Done

- `champs/mod.rs` (#47): `begin_close`/`finish_close`, `CloseStep`, `run_tier_fetch`, `settle_meta_half`, `run_pool_refresh`, `run_champion_fetch`, `GameImg`, `ChampsCtx::icon_of`/`slug_of`, `select_champion`, `current_rank` narrowed to `pub(crate)`. No caller in app tests, tests/ or tools; `DrawerState`/`ChampsTab`/`StateCell` stay pub (integration tests; static_data re-export).
- `champs/mod.rs` (#48): test renamed to `a_champion_answer_after_another_pick_is_dropped_ok_and_err` (body tests only another pick; clear is covered by the sibling test).
- `champs/name_order.rs` (#60): deleted local `poll_to_end`, calls shared `test_support::wait_immediate`; `sorted_by_webview`/`run_name_order` to `pub(crate)`.
- `champs/picker.rs` (#76): RankDropdown arrows via core `roving_next` (same wrap arithmetic for every reachable active index, count is the non-empty RANK_OPTIONS).
- `champs/picker.rs` (#78): extracted `ChampSearchIcon` component, used in RecControls; markup identical to the inline svg (builds adoption: see Cross).
- `champs/picker.rs` (#79): CustomizeToggles uses core `element_key`/`element_on` instead of hand-built `recElem_` key and `!= Some("0")` (element_on is exactly that comparison).
- `champs/picker.rs` (#89): `RecControls`/`ChampAutocomplete` to `pub(crate)`; `QpTile`/`QuickPickView` stay pub (tests/champs_ssr.rs).
- `champs/quick_pick.rs` (#94): local `ProfileBackend` test double replaced by shared `test_support::Scripted` (GetProfile assertion kept in the closure).
- `champs/quick_pick.rs` (#104): `profile_usage` now private (only own file uses it); `run_profile_load`/`QuickPick` to `pub(crate)`.
- `champs/tier_lists.rs` (#105): `TierLists` to `pub(crate)`; `RowProps`/`ToggleProps`/`TableProps`/`TierScreen`/`TierListBody`/`SegRow`/`SegOption` stay pub (tests/champs_ssr.rs).
- `champs/tier_lists.rs` (#106): removed classes with no CSS/test/spec mention anywhere: `tier-table-col-tier`, `tier-table-champ`, `seg-icon-svg` (3 svgs).
- `champs/tier_lists.rs` (#109): SegRow keyboard movement via core `roving_next` (Right/Down and Left/Up wrap identically, Home/End map to 0/count-1; non-arrow keys still return before preventDefault).
- `champs/tier_lists.rs` (#114): toggle label via core `replace_tokens`; every `tiers.expand` value has exactly one `{n}`, `tiers.collapse` none, so identical to `replacen(...,1)`.
- `champs/tier_lists.rs` (#121): TierLists builds the id-to-name map in a `use_memo` over `ctx.champs` and passes it to `screen_of` instead of rebuilding/cloning it every render.
- `champs/trends/chart.rs` (#136): `escape_text`/`point_title_markup` private, `TrendChart` to `pub(crate)` (only trends/cards.rs uses it).
- `champs/trends/mod.rs` (#137): `TrendsHandle::sync` uses core `rec_tier`/`rec_region` (filter-empty-then-default is their exact definition). Also `fetch_trends`/`run_fetch`/`TrendsContent`/`busy_attribute` to `pub(crate)` (no integration-test caller; detail uses busy_attribute and TrendsContent inside the crate).
- `champs/trends/mod.rs` (#160): `write_route` doc now explains the dropped eval (hash signal is the page record).

## Deleted tests

none (one test renamed, see above; `poll_to_end` in name_order and `ProfileBackend` in quick_pick were helpers/doubles, not tests)

## Cross

- #46: in `detail/mod.rs` (2 sites), `live/board/mod.rs`, `live/draft/mod.rs` replace inline `rec_tier(prefs.get(REC_TIER_V1))` with `current_rank(&state)` where an AppState is at hand (the detail site over a bare PrefStore cannot).
- #73: unify `filter_champs`/`champ_by_name` (core champs_model) with `filter_champions`/`champion_by_name` (core builds_model/champions) inside companion-core; catalog types and sort source (webview ranks vs root locale_compare) differ today.
- #78: in `builds/mod.rs` ChampionSearch, replace the inline magnifier svg with `crate::champs::picker::ChampSearchIcon`.
- #85: in companion-core `rec_model/head.rs` make `rank_label` pub and re-export it from `rec_model`; then picker `rank_label` (owned) can be deleted and call it with `option.value` (unknown values cannot occur there).
- #125: extract a shared diagnostics details component (e.g. in trends/cards.rs, pub(crate)) and adopt it in detail/mod.rs, profile/search.rs, live/board/mayhem.rs.
- #129: move the identical trends `champs()` fixture (chain_tests, tests/champs_trends_ssr.rs, core tests/trends_view.rs) into a shared test home (core test-support or app tests/common + champs test_support) and update all three files.
- #134: in `champs/test_support.rs` give `wait_immediate` a poll budget that panics instead of spinning forever; same for the local copies in data/static_data.rs tests and live/draft/chain_tests.rs.
- #143: add a generic invoke-validate Value helper (pub(crate), trends/mod.rs) and adopt it in detail/mod.rs and live/board/mod.rs.
- #149: either inline `busy_attribute` at its single caller detail/mod.rs:609 and delete the helper, or adopt the helper at the ~38 inline aria-boolean sites; pick one direction centrally (visibility already narrowed here).

## Bugs

- #101 (`champs/quick_pick.rs`, QpTileView): trigger — focus the favourite star and press Enter or Space. The keydown bubbles to the tile div, whose handler selects the champion; the star itself only toggles on click and has no keydown handler. Wrong result: keyboard activation of the star selects (and Enter also clicks the star) instead of only toggling the favourite.

## Checks for the orchestrator

- Run `cargo fmt` in the app workspace first (several new lines are long), then `scripts/gates.sh rust` (fmt/clippy/tests in both workspaces).
- App tests most exposed: `champs_ssr` (SegRow, tier classes, QuickPickView), `champs_trends_ssr`, `champs_events`, plus unit tests in champs/mod.rs, name_order.rs, quick_pick.rs.
- Then `npm run verify` (preview suite pins tier/trends markup; the removed classes had no spec mention, but snapshots were not regenerated here).
- Compile-risk spots worth a first look: `use_memo` shape in TierLists, Scripted closures in quick_pick tests, `pub(crate)` Dioxus components (GameImg, TierLists, ChampAutocomplete, TrendChart, TrendsContent), and the `replace_tokens` temporary in tier_lists.
