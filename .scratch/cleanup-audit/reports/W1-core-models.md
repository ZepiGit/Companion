# W1-core-models report

Worker wave-a2-4-b1. Edits only in ticket-owned paths under `crates/companion-core/src/`.
No builds/tests/linters/formatters run (orchestrator gates). Total for the 16 files below:
~42 lines added, ~106 lines removed (git numstat, rounded).

## Done

- C-06 (owned subset): deleted the fully unreferenced items in owned paths — `build.rs` (`BuildData::default_container`, `BuildData::champion`), `item_status.rs` (`ItemLoads::has_table`), `live_board/dashboard.rs` (`dragging_now`). Files: build.rs (-10), item_status.rs (-5), live_board/dashboard.rs (-5). Proof: `rg -w` over crates/tests/tools/scripts found only the definitions (`.champion(` hits belong to hub/env/action types with different signatures).
- DC-core-models-terra:F4 / DC-core-models-kimi-p1:F1 / DC-core-models-muse:F4: same deletions as C-06 above (default_container, champion, has_table).
- DUP-cross-crate-sol-p3:F8 (partial): default_container, has_table, dragging_now deleted; VERSION_TTL / is_disposed / OverlayPanelPositions / MinimapCalibrations live outside owned paths (see "Needs another area").
- DC-core-cards-kimi-p2:F4 / DC-core-cards-terra:F2 / ARCH-core-terra:F1 / FE-core-views-terra:F1 / DUP-core-a-terra:F5 / Q-core-terra:F1 / DC-core-cards-muse:F1 / DUP-core-a-muse:F9 / FE-core-views-muse:F1 (partial, dashboard part): `dragging_now` deleted (dashboard.rs -5). The other named items (`is_disposed`, `preview_on()`, `DetailPage::requested`) are outside owned paths or test-used — see below.
- DC-core-rest-kimi-p2:F1: deleted `InsertionCache::len` and `InsertionCache::is_empty` (profile_history/cache.rs -8, no remaining callers in app/core tests; clippy len_without_is_empty no longer applies without `len`).
- DC-core-models-kimi-p2:F3 / DC-core-models-muse:F9 (HOSTS part): deleted `pub const HOSTS` (rec_model/render.rs -3) and its re-export (rec_model.rs -1). Only definition + re-export existed.
- DUP-core-b-terra:F5 / Q-core-terra:F5 / DUP-core-a-muse:F10 / DUP-core-b-muse:F2 / Q-core-muse:F3 / DC-core-models-muse:F6 / DC-core-models-kimi-p2:F2 (role_key part each): deleted the verbatim copy of `role_key` in rec_model/matchups.rs (-11) and widened rec_model/head.rs `role_key` to `pub(super)` (+1/-1); matchups.rs now imports it (`use super::head::{rank_label, role_key}`). Bodies were identical (only the parameter name differed).
- DUP-core-b-muse:F3 / DUP-cross-crate-muse-p3:F7 (normalize_role part): `trends::normalize_role` in trends.rs now delegates to the identical `crate::context::normalize_role` (trends.rs +2/-9); public API and callers unchanged.
- DUP-core-b-muse:F4: `profile_overview::replace_tokens` (String values) now delegates to `champs_model::replace_tokens` (&str values) via a borrowed view (profile_overview/mod.rs +4/-4); fold order and output identical, its unit test still exercises the same behaviour through the wrapper.
- DC-core-rest-muse:F11 / DUP-core-b-terra:F4 / DUP-cross-crate-muse-p3:F16 / DUP-core-b-muse:F7 / DC-core-rest-kimi-p2:F4 (accounts part): extracted `valid_unique_puuid_rows` in profile_overview/accounts.rs (+19/-24 total in file); `favorite_accounts` and `recent_accounts` both use it, filter/dedup/order and the recent-cap-after-deserialize order unchanged.
- DUP-cross-crate-muse-p3:F14 (partial): `MAX_DATE_MS` is now defined once as `pub(crate)` in profile_history/time.rs (+1/-1) and imported by profile_overview/clock.rs (+1/-2); same literal value. The third copy in overlay/jungle_route.rs is outside owned paths (see below).
- DUP-core-b-muse:F10 (hits_text part): the three identical `profile.col.hits.owned` replace_tokens blocks in profile_collection/view.rs (Icons/Wards/Emotes) replaced by one `owned_hits` closure (+9/-21 in file).
- DC-core-cards-kimi-p1:F5 (partial): removed 7 unused root re-exports from draft_board.rs (+2/-5): `banner_matchup`, `resolve_champion`, `second_line`, `BannerInputs`, `BannerView` (banner), `MatchContext` (context), `BoardView` (view). Grep proof: no `draft_board::<name>` root-path use anywhere (all consumers use the `banner::`/`context::`/`view::` submodule paths or `super::` imports); the other root re-exports (BannerEnv, recommendation_matches, champ_id, DraftSession, Effect, Env, LiveSignal, Outcome, Request) are used via the root and were kept. Underlying items stay `pub` in their pub submodules.
- DC-core-models-kimi-p3:F2 (partial): `ChartSpec::layout()` and `ChartSpec::geometry()` in trends/chart.rs gated with `#[cfg(test)]` (+2). Only same-file unit tests call them; product code uses `layout_at`/`geometry_at` (verified by grep over core src/tests and companion-app).

## Deleted tests

none — no test was deleted or weakened. The only test-touched items are the `#[cfg(test)]`-gated chart wrappers (still available to the same-file unit tests) and the `replace_tokens` wrapper (its unit test unchanged).

## Skipped

- [WAVE2-JS] DUP-cross-crate-sol-p3:F1, DUP-core-b-terra:F1, DUP-core-a-muse:F1, DUP-core-a-terra:F1, DC-core-cards-kimi-p1:F4, DUP-cross-crate-muse-p3:F9, DC-core-models-kimi-p1:F3, DUP-core-b-muse:F1, DUP-cross-crate-muse-p3:F2, FE-core-views-terra:F4, DC-core-cards-kimi-p2:F3, DUP-core-a-terra:F2, DC-core-rest-kimi-p2:F3, DC-core-rest-terra:F7, DC-core-rest-muse:F9, DC-core-models-muse:F6 (truthy part), DC-core-models-kimi-p2:F2 (number part), DC-core-models-kimi-p3:F4: JS-semantics helpers (truthy/number/js_string/whitespace) — ticket rule 9 forbids changing them in this wave; left for the central merge.
- DC-core-models-muse:F10, Q-core-terra:F6, DC-core-cards-muse:F7, DC-core-cards-kimi-p2:F6: bulk `pub` visibility narrowing skipped — lead note requires compiling both workspaces to judge; this ticket forbids running builds. The one widening made (role_key to pub(super)) was required for the dedupe above.
- DUP-cross-crate-sol-p3:F5: `champion_by_name` (BTreeMap, ascending-id iteration) vs `champ_by_name` (slice in caller order) — same search algorithm but different input representation and tie-order guarantee; delegating would reorder ties / change duplicate-id behaviour. Behaviour differs, skipped.
- DUP-cross-crate-muse-p3:F6: `grouped_number` vs `locale_int` (owned by another ticket, overlay/next_buy.rs) vs `group_integer` (i128, sign handled inside the digit string) — not provably identical for every input from owned paths alone; skipped (see "Needs another area").
- DC-core-models-muse:F8: `narrow` vs `from_data_dragon` item-row construction overlaps only in tags/maps/from parsing; remaining fields differ (lead: abgeschwächt). Skipped.
- DC-core-rest-kimi-p1:F7: `Collator::root()` — weakened finding; it is used by core/tests/profile_collection.rs and the suggested replacement reads worse (lead note). Skipped.
- DC-core-rest-muse:F10: RankedEntry/SeasonRank serde-field dedupe via flatten risks changing the JSON form (lead note: seam). Skipped.
- DUP-core-b-muse:F11: runes_preview primary/secondary mini loops — abgeschwächt, ~10 lines, loops differ in skip/take and the separator. Skipped as marginal.
- DUP-core-b-muse:F10 (group-building part): the 2x group construction in profile_collection/view.rs differs (order argument, key sources). Only the hits_text template was merged.
- Q-core-muse:F3 (asset_version fallback / test store() parts): not verified identical across all copies from owned paths; skipped (role_key part done).
- DC-core-models-kimi-p3:F2 (y_bounds part): `y_bounds` is productively used (trends/view.rs); lead calls the remainder inline cosmetics only. Skipped.
- DC-core-cards-kimi-p1:F3: `LiveRec::unavailable` / `live_unavailable()` — sole reader is one assertion inside a multi-assertion live-session unit test in the same file (session.rs:2557); removing it would weaken that test, which ticket rules 3/6 forbid outside DEAD WITH OWN TESTS / EXPLICIT. Skipped.
- Q-core-terra:F1 (DetailPage::requested part): used by companion-app remount_tests.rs:323 — not unused; left alone.
- DC-core-rest-kimi-p2:F2 (RowView::expandable / Field::is_some parts): no symbols of those names found under profile_overview at current HEAD (rg `fn expandable|fn is_some` empty) — already gone or renamed; the recap_model part is in "Needs test-support feature".

## Needs another area

- C-06 / DUP-cross-crate-muse-p3:F12 / DUP-core-a-terra:F5: `crates/companion-core/src/overlay/next_buy.rs:318` — delete dead `pub const VERSION_TTL` (grep: only the definition in src; the live constants are item_status::VERSION_TTL_MS/REVALIDATE_BACKOFF_MS). Owner: overlay ticket.
- C-06 / DC-core-cards-muse:F1: `crates/companion-core/src/overlay_control.rs:190` — delete `OverlayControl::is_disposed` (grep: only definition). Owner: core-overlay ticket.
- DC-core-cards-kimi-p2:F4 / DC-core-cards-muse:F1 / FE-core-views-muse:F1: `crates/companion-core/src/overlay_cards/control.rs:115` — delete `ControlState::preview_on()` getter (field `preview_on` is used internally; no `.preview_on()` caller exists). Owner: core-overlay ticket.
- FE-core-views-muse:F1: `crates/companion-core/src/overlay_cards/registry.rs:89` — `has_details()` returns literal `true`, used only by core/tests/overlay_cards.rs; needs the test-support decision below or inlining `true` in that test (test file is outside owned paths).
- C-06 rest: `crates/companion-app/src/data/static_data.rs:694` (now `ItemWaiters` alias area), `crates/companion-overlay/src/app.rs:409/1953` (`replace_state`, `default_plate`), `crates/companion-overlay/src/backend_pipe.rs:22`, `crates/companion-core/src/builds_model/catalog.rs:552` — items listed in C-06 but not in this ticket's owned paths (catalog.rs:552 was not re-verified here); owners per their own tickets.
- DUP-cross-crate-sol-p3:F8: `crates/companion-core/src/prefs.rs:672/688` — delete `OverlayPanelPositions` / `MinimapCalibrations` aliases (grep: only definitions). Owner: core-rest ticket.
- DUP-cross-crate-muse-p3:F14: `crates/companion-core/src/overlay/jungle_route.rs:33` — replace local `MAX_DATE_MS` with `crate::profile_history::time::MAX_DATE_MS` (now `pub(crate)`, same value). Owner: core-overlay ticket.
- DUP-cross-crate-muse-p3:F6: `crates/companion-core/src/overlay/next_buy.rs:258` — decide `locale_int` vs `builds_model::grouped_number` centrally and delete one; callers of `locale_int` live outside owned paths. Owner: core-overlay ticket.

## Needs test-support feature

All of these are used only by integration tests (`crates/companion-core/tests/*`, outside owned paths) or by another crate's tests, so gating/deleting them here would break those tests; they need a shared test-support feature (or moving the harnesses) instead:

- DC-core-models-terra:F1 / DC-core-models-kimi-p1:F2: `BuildData::parse`, `BuildStore`, `check_container`/`check_build`/`check_*`, `BuildStore::builds_raw` (build.rs) — used by core/tests/build.rs (incl. builds_raw at tests/build.rs:277). `MAYHEM_VISIBLE_CARDS` (champs_model.rs:1113) — used by core/tests/champs_model_rules.rs:957/962 (also DC-core-models-muse:F9, E3-TEST).
- DC-core-cards-kimi-p1:F2 / DC-core-cards-muse:F4: `draft::live_matchup::key` (draft/live_matchup.rs:210) — used only by core/tests/draft.rs:99-100 (golden dispatcher).
- Script/oracle harness modules (DUP-cross-crate-sol-p3:F9, DC-core-cards-terra:F1, DUP-core-a-terra:F7, FE-core-views-terra:F2, DC-core-cards-kimi-p1:F1, DC-core-cards-muse:F6, DC-core-cards-muse:F9, Q-core-muse:F4, DUP-cross-crate-muse-p3:F11, DUP-core-a-muse:F5, FE-core-views-muse:F3, DC-core-cards-kimi-p2:F1): `draft_board::script` and `live_board::script` (incl. `result_of`/`wait_result`/`take()`) — used cross-crate by companion-app/tests/live_*_ssr.rs and core/tests/draft_board.rs. Move behind a test-support feature; do not delete.
- DC-core-rest-kimi-p1:F6 / DC-core-rest-terra:F1 / DC-core-rest-muse:F5: `profile::pool_matches` (profile.rs:760) — used only by core/tests/profile.rs:861.
- DC-core-rest-kimi-p2:F2 / DC-core-rest-muse:F6: `sidebar::recap_model` (profile_overview/sidebar.rs:247) — used only by core/tests/profile_overview.rs:537/572/583/596. Product uses `recap_model_of_rows`.
- DC-core-models-terra:F2 / DC-core-models-terra:F3 / DC-core-models-kimi-p2:F1 / DC-core-models-muse:F1: `TrendsController`, `default_context`, `game_length_label` (trends.rs) — used only by core/tests/profile.rs (TrendsController:234, game_length_label:318/368/1093-1096).
- DC-core-models-terra:F5: `POINT_HOVER_RADIUS` (trends/chart.rs:28) — used only by core/tests/trends_view.rs:16/274.
- DC-core-models-kimi-p3:F3: `TrendsPage::restore`, `TrendsPage::context`, `TrendsPage::seq` (trends/page.rs) — used by core/tests/trends_view.rs:420 and companion-app/src/champs/trends/remount_tests.rs (context/seq). Product uses `restore_in_page`.
- DC-core-models-muse:F9 (MAYHEM part): see first bullet.

## Checks for the orchestrator

- `cargo fmt --all -- --check` (root workspace) and clippy `-D warnings` for companion-core — most likely to catch the cfg(test) chart wrappers, the unused-import risk from the removed getters/re-exports, and formatting of the new closure/helper.
- `cargo test -p companion-core` (root workspace), especially: tests/build.rs (unchanged build API surface), tests/profile_history.rs (cache behaviour without len/is_empty), tests/profile_overview.rs (replace_tokens delegation + accounts dedupe), tests/profile_collection.rs (hits_text closure), tests/trends_view.rs + chart unit tests (cfg(test) layout/geometry), tests/draft_board.rs (root re-export removal).
- Companion-app workspace tests (`cd crates/companion-app && cargo test`): live/draft and trends remount tests use `draft_board::{...}` root imports and `TrendsPage` accessors — verifies the re-export trim did not remove a used name.
- `cargo clippy --all-targets --all-features -- -D warnings` in both workspaces (integration tests are separate crates and will surface any visibility mistake).
