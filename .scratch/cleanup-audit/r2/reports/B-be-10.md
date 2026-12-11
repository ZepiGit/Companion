# B-be-10 report

## Done

- `cache.rs` — `MAX_TTL_SECS` doc (#2): removed the sentence about old `parse:` keys
  from the removed Parse.bot sources. Proof: `rg "parse:"` in the crate shows no
  producer of such keys; the replacement sentence states only the retention behavior
  the code performs (`init_persistence`/`PersistJob::run` drop entries aged
  `>= MAX_TTL_SECS`). No code changed.
- `cache.rs` — `cache_get_ttl`, `cache_get_stale` (#18): narrowed `pub(crate)` to
  `pub(super)`. Proof: repo-wide search shows production callers only in
  `resolver.rs`, `synergies.rs`, `tier_list.rs`, `trends.rs` (all children of
  `recommendations`, reached via the existing `use cache::*` + `use super::*` chain,
  the same pattern `cache_get` already uses) plus `cache.rs` itself. `now_secs`
  stays `pub(crate)` because `mayhem.rs` (outside `recommendations`) imports it;
  `flush`/`init_persistence` stay `pub` because `startup.rs`/`inproc.rs` call them.
- `deeplol.rs` — dead `retain`s in `deeplol_matchups` (#21): both `favored.retain`
  and `counters.retain` deleted. Proof of identical behavior: `matchups` is built
  from `strong.iter().chain(weak.iter())` clones before the favored/counters
  selection, then deduplicated keeping the first row per `championId`; every
  strong/weak row therefore has its `championId` present in `matchups`, so the
  retain predicates were always true.
- `deeplol.rs` — ARAM guard in `deeplol_matchups` (#24): removed the
  `if position == "ARAM"` early return; the parameter is now `_position`. Proof:
  the only production caller is `deeplol_normalize`, and `resolver.rs`
  `build_candidate` dispatches `"deeplol"` only when `rec_queue(position) == "SR"`,
  so `position` is one of AUTO/TOP/JUNGLE/MID/ADC/SUPPORT there. The existing test
  call with `"ARAM"` passes an empty `match_up` object, which without the guard
  yields the same empty envelope, so no test assertion changed.
- `deeplol.rs` — `DEEPLOL_LANES` table (#27): `deeplol_lane` and `deeplol_lane_back`
  now both look up one const table instead of two mirrored matches. Proof: same
  five pairs, unknown values still pass through unchanged (`.unwrap_or(p)` /
  `.unwrap_or(l)`), pinned by the existing `deeplol_lane_maps_middle_both_directions`
  test.
- `deeplol.rs` + `opgg.rs` + `normalize.rs` — `top_by_win_rate` / `MATCHUP_TOP_N`
  (#31, #107, #118, #121): new helper in `normalize.rs` sorts references by
  `winRate` (total-order, stable) and clones only the top `MATCHUP_TOP_N` (8)
  rows. `matchup_envelope` no longer clones the full list twice (#118);
  `opgg_synergies` uses it instead of sort+truncate(8); `deeplol_matchups` uses it
  for favored/counters (strong/weak are still pre-sorted as before because the
  `matchups` chain order depends on it, and re-sorting the already-sorted rows
  stably yields the same top 8). Proof of identical output: same comparator
  (`f(&b["winRate"]).total_cmp(...)`), same stable input order, same limit 8.
- `deeplol.rs` — `DEEPLOL_MIN_MATCHUP_GAMES` (#40): const `150` replaces both
  hardcoded thresholds in `deeplol_matchups` (rows filter and synergies filter).
- `normalize.rs` — `plus_escaped` (#36): `deeplol_at` now calls the shared helper;
  the body is the identical `tier.replace('+', "%2B")` call.
- `normalize.rs` — `sorted_ids` (#104): shared by `sanitize_rec` core dedup,
  `distinct_item_builds` canonical key and the mayhem-page row identity check in
  `opgg.rs`; each site previously did `ids_vec` + `sort_unstable` inline.
- `normalize.rs` — `append_unique_ids` (#102): backs the `opgg.rs` late-items loop;
  first-seen order and membership test (`contains` before `push`) unchanged.
- `normalize.rs` — `describe_sections` (#57): removed the redundant
  `(section == "trends" && value[section]["status"] == "available")` clause.
  Proof: `section_present` returns exactly that expression for `"trends"`
  (normalize.rs, `section_present` first branch), so the disjunction was equal to
  its left operand for every input.
- `normalize.rs` — `mode_for_queue` (#75): `rec_mode` and `candidate_compatible`
  now share the SR→RIFT mapping. Proof: `rec_queue` returns only
  SR/ARAM/ARENA/MAYHEM/UNKNOWN, and for each the helper returns what both previous
  expressions returned.
- `normalize.rs` + `mod.rs` — `normalize_region` visibility (#85): `pub` →
  `pub(crate)` and `pub use` → `pub(crate) use`. Proof: repo-wide search shows no
  caller outside `companion-backend`; the only caller outside the `recommendations`
  module is `pick_advisor.rs` in the same crate.
- `mod.rs` — synergies doc (#46): the module doc now says op.gg is primary and the
  cached Deeplol KR matchups take over on failure labeled via `fallbackSource`,
  matching `synergies.rs` `fetch_synergies`. Doc-only change. Also narrowed
  `pub use transport::http` to `pub(crate) use` under #18 (callers are same-crate
  modules: `game_watcher.rs`, `jungle_route.rs`, `lolalytics_direct.rs`,
  `riot_api.rs`, `season_archive.rs`, `updates.rs`).
- `opgg.rs` — `opgg_mode_url` MAYHEM arm (#87): arm deleted, doc updated. Proof:
  production callers are `opgg_aram` (reached from `resolver.rs` only for
  non-SR positions after the MAYHEM arm that routes to `opgg_mayhem_page`) and
  `trends.rs`, where MAYHEM returns `unavailable_trends` before `opgg_mode_url`
  is called. The remaining `_` arm is unchanged.
- `opgg.rs` — `win_rate_of` (#106): one helper replaces the four inline
  `f(&x["win"]) / f(&x["play"]).max(1.0)` expressions in rune pages, `top_rates`,
  skills and `lane_matchups`. The validated variant inside `distinct_item_builds`
  (win within [0, play]) is intentionally untouched because it differs.
- `opgg.rs` — redundant duplicate check in `distinct_item_builds` (#112): removed
  the `selected.iter().any(|chosen| chosen["ids"] == candidate["ids"])` pre-check.
  Proof: candidates come from `grouped`, whose keys are non-empty id lists, so an
  identical set has `shared == min_len`, i.e. `overlap == 1.0`, and is dropped by
  the existing overlap gate in the same iteration.
- `opgg.rs` — mayhem first-pass comment (#116): comment above `inline_values`
  explains the empty map means "do not follow $L references in pass 1; per-row
  walks resolve them against the full map". Comment-only.
- `opgg.rs` — test doc/name fixes (#89, #92): the tier-mapping doc above
  `opgg_normalize_arena_maps_prism_and_empty_runes` replaced with a description of
  that test; `matchup_envelope_sorts_with_nan_win_rates_without_panicking` renamed
  to `..._with_missing_win_rates_...` with corrected comment (`f(null) == 0.0`, so
  the rows exercise the missing-rate path, not NaN). Proof the old name was not
  referenced elsewhere: repo-wide search for both names finds only `opgg.rs`.
- `opgg.rs` — new offline test `skill_order_falls_back_to_the_mastery_build` (#119):
  fixture without a top-level `skills` order; asserts the order (and priority)
  from `skill_masteries[0].builds[0]`. APS: covers the fallback previously only
  exercised by the live `test_opgg_skill_order_fallback` test.
- `probuilds.rs` — `champion_id == 0` bypass (#133): filter is now only
  `m["championId"].as_i64() == Some(champion_id)`. Proof: the sole production
  caller `fetch_probuilds` is invoked from `inproc.rs` with the champion id of the
  selected catalog champion (the app builds the args from the champion detail
  page); the only other caller is the ignored live test (`222` and `-1`, both
  unaffected). Behavior for every id != 0 is unchanged.
- `probuilds.rs` + `mod.rs` — `fetch_probuilds` visibility (#147): `pub` →
  `pub(crate)` (fn and re-export). Proof: repo-wide search shows the only caller
  is `inproc.rs:479` in the same crate; the `companion-app` function of the same
  name is its own wrapper over the `FetchProbuilds` command.

## Deleted tests

- `opgg_mode_url_uses_the_mayhem_slug` (`opgg.rs`): deleted together with the
  MAYHEM arm of `opgg_mode_url` (#87). Proof: repo-wide search for
  `opgg_mode_url` shows production callers in `opgg_aram` and `trends.rs`, neither
  of which can pass `"MAYHEM"` (resolver routes MAYHEM to `opgg_mayhem_page`
  first; trends short-circuits MAYHEM to `unavailable_trends`), and the deleted
  test was the only remaining caller exercising the MAYHEM arm. The test asserted
  nothing about live code paths.
- No other tests deleted. One test renamed
  (`matchup_envelope_sorts_with_nan_win_rates_without_panicking` →
  `matchup_envelope_sorts_with_missing_win_rates_without_panicking`, #92) and one
  test added (`skill_order_falls_back_to_the_mastery_build`, #119).

## Cross

- #11: `crates/companion-backend/src/augment_provider.rs` lines 92, 519, 722 inline
  the `SystemTime::now().duration_since(UNIX_EPOCH)...unwrap_or(0)` pattern.
  Replace each with `crate::recommendations::now_secs()` (already re-exported
  `pub(crate)` in `mod.rs:78` and used the same way by `mayhem.rs`).
- #12: atomic write variants outside owned files — `image_cache.rs` (tmp+rename),
  `settings.rs` (sync_all+rename), `static_data.rs` (tmp+rename),
  `jungle_tracker.rs` (tokio rename), `mayhem.rs` (plain write, see #14). Share
  one helper based on `cache::write_atomic`; decide centrally whether the
  `settings.rs` fsync (`sync_all`) is required semantics or dropped.
- #14: `mayhem.rs:112` `write_file` does a plain `fs::write(path, contents)`.
  Change the default fn body to write `path.with_extension("tmp")` then rename
  over `path` (same failure return `false`), keeping the injectable
  `write_file: fn(&Path, &str) -> bool` field so the gated-write test keeps working.
- #28: `versions.json` is fetched independently in `data_dragon.rs:130`,
  `jungle_tracker.rs:1043`, `static_data.rs` (`VERSIONS_URL`, line 34; list parse
  line 831) and `deeplol.rs` (`game_version_candidates_from`). Introduce one shared
  fetch+parse of the version list and one Major.Minor derivation; preserve each
  caller's caching/failure semantics (deeplol: 1 h cache, failures never cached;
  `current_patch` in `resolver.rs` reads the shared list).
- #36 (blitz side): `blitz.rs:188` inlines `blitz_tier(tier).replace('+', "%2B")`.
  Replace with `plus_escaped(blitz_tier(tier))` (helper now in `normalize.rs`).
- #37-related stale marking (#137): `resolver.rs:285,345`, `tier_list.rs:83`,
  `trends.rs:635` set `"stale": true` inline after `cache_get_stale`. Replace each
  with `cache_get_stale_marked` where the value flows directly (probuilds.rs and
  synergies.rs already use it); keep the extra `candidate_fresh`/`!fresh` logic in
  `synergies.rs:45` as is.
- #74: `lolalytics_direct.rs:240` `slug()` special-cases `"monkeyking"` →
  `"wukong"`. `slug_candidates` (`normalize.rs`) additionally inserts `"renata"`
  first for RenataGlasc. Before adopting `slug_candidates(...).first()` there,
  verify the real lolalytics Renata slug; the monkeyking mapping itself is identical.
- #78: rename `f` in `normalize.rs` (e.g. to `rate_value`) and update every caller:
  owned `deeplol.rs`/`opgg.rs` plus non-owned `blitz.rs` and `tier_list.rs`
  (`rg "\bf\(&" crates/companion-backend/src/recommendations/`).

## Bugs

- #54 (normalize.rs `source_context`): `metadata.population` is read with
  `.as_str().unwrap_or(...)`. Trigger: any provider whose normalized metadata
  carries a numeric population — Deeplol writes `lanes_sum` (i64) at
  `deeplol.rs` (`"population": lanes_sum`), Lolalytics writes a numeric population
  (`lolalytics_direct.rs`, asserted numeric in its tests). Effect: the numeric
  population is always silently replaced by the fallback label (`"ranked-solo"`
  for SR, the queue name otherwise) in `context.population`, so provenance never
  shows the actual sample size for those providers. Not fixed here because
  changing the emitted `context.population` value is a runtime/output change
  (rule 4) and the label-versus-count semantics need a central decision.

## Checks for the orchestrator

- `cargo fmt --all -- --check` (root workspace) and in `crates/companion-app`
  (fmt only if that workspace is gated; no app-crate files were touched).
- `cargo clippy --all-targets --all-features -- -D warnings` for the root workspace
  (`companion-backend` is the touched crate; watch for unused-import or
  visibility warnings around `cache_get_ttl`/`cache_get_stale`, `plus_escaped`,
  `top_by_win_rate`, `sorted_ids`, `append_unique_ids`, `win_rate_of`).
- `cargo test -p companion-backend` focused runs first:
  `recommendations::deeplol::tests`, `recommendations::opgg::tests`,
  `recommendations::cache::tests`, `recommendations::normalize::tests`,
  `recommendations::probuilds::tests` — in particular
  `deeplol_matchups_guards_and_envelope` (ARAM arm removed),
  `matchup_envelope_keeps_full_lane_list_beyond_top_and_bottom_eight`,
  `matchup_envelope_sorts_with_missing_win_rates_without_panicking` (renamed),
  `skill_order_falls_back_to_the_mastery_build` (new),
  `version_list_cache_rolls_over_after_one_hour`,
  `lane_matchups_give_the_advisor_its_meta_win_rate_without_synergies`.
- Full `cargo test --workspace` (root) and the app-crate suite per CLAUDE.md
  (`cd crates/companion-app && cargo test`), plus `scripts/gates.sh rust` if time
  permits. No frontend/preview files were touched, so `npm run verify` should not
  be required for this ticket, but CLAUDE.md's commit gate applies to the merge.
- Confirm `pick_advisor.rs` still compiles against the narrowed
  `pub(crate) normalize_region` re-export and `inproc.rs` against the narrowed
  `pub(crate) fetch_probuilds` re-export (both same-crate, covered by clippy/test).
