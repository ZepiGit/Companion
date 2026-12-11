# B-be-11 report

Owned paths edited: all five owned files.
`crates/companion-backend/src/recommendations/resolver.rs`,
`synergies.rs`, `tier_list.rs`, `transport.rs`, `trends.rs`.
No file outside the owned paths was edited. No tests were deleted.
No builds/tests/linters were run (per ticket rules); verification was by
repo-wide search after every edit.

## Done

- `resolver.rs` — removed redundant `#[allow(clippy::type_complexity)]` on
  `candidate_score` (finding 38); the `CandidateScore` type alias already
  carries the complexity. Proof: alias at `type CandidateScore = ...`,
  return type is the alias.
- `resolver.rs` — new `CONTEXT_MATCH_FIELDS = ["region", "tier", "queue"]`
  const (31/34); used in `choose_candidate` (top-level field copy),
  `auto_cached` (degraded check) and the `fetch_recommendations`
  sufficiency check. Identical field list and iteration order.
- `resolver.rs` — new `failure_key(key)`, `syn_key(...)`,
  `syn_data_key(...)`, `matchups_key(...)` helpers plus
  `FAILURE_TTL_SECS = 60` and `DEGRADED_RECHECK_SECS = 300` consts
  (22/27/29/33/36/37/50/51/52/53/57). All former hand-built
  `syn:`/`syn-data:`/`matchups:`/`{key}:failure` keys in `resolver.rs`
  (production + tests) and `synergies.rs` now call these helpers; verified
  by search that the format literals remain only inside the helpers.
  Repo-wide search showed no other `syn`/`syn-data`/`matchups` key builders
  in `companion-backend/src`, and the only `:failure` builders were in
  `resolver.rs`.
- `resolver.rs` — extracted `stale_if_compatible(cache, key, requested)`
  (14/24, cluster 9/11/28/47/48); both stale-return sites in
  `build_candidate` (failure-cooldown branch and error branch) now call it.
  Same operations in the same order: `cache_get_stale`, filter
  `candidate_compatible(..., false)`, set `stale = true`.
  Note: the synergies deeplol fallback deliberately keeps its own marking
  (`stale = !fresh`), which differs from `cache_get_stale_marked`.
- `resolver.rs` — `weak_keyed_lock` (35): dead-entry pruning (`retain`)
  now runs only after a key miss instead of on every call. Returned lock
  identity/single-flight semantics unchanged; hit path is O(1).
- `synergies.rs` — contract-test comment (44/45): removed the false
  `ui/main.js` / `ui/shared.js` contract-source reference; the comment now
  names the app renderer as the contract holder. No assertion changed.
- `tier_list.rs` — contract-test comments (62/63/64): removed the false
  `ui/main.js` references (`renderTierList`/`loadTierList` in ui/main.js)
  from the header and field-list comments. No assertion changed.
- `transport.rs` — doc correction (92): `provider_request` doc no longer
  claims the transport is shared by all build adapters; it now states that
  adapters calling `http()` directly (e.g. the Blitz Mayhem page fetch in
  `blitz.rs`, which uses `http().get(...)`) bypass cooldown/retry.
- `transport.rs` — removed `RETRY_ATTEMPTS` (103/101/102);
  `RETRY_BACKOFF_MS` is now `[u64; 1] = [400]`. The retry loop iterates the
  same `[Some(400), None]` sequence. Repo-wide search: `RETRY_ATTEMPTS`
  had no other references.
- `transport.rs` — renamed `ist_transient` to `is_transient` (104)
  (definition, the one production call site, and all test call sites).
  Repo-wide search before the rename showed references only in
  `transport.rs`; after the rename `ist_transient` has zero hits.
- `trends.rs` — `trends_tier` (124/130/138) now matches the input against
  `companion_core::champs_model::RANK_OPTIONS` values with the emerald
  fallback instead of a hand-written 8-arm match. Verified identical set:
  gold, platinum, emerald, diamond, master, grandmaster, challenger, all;
  trim + ASCII-lowercase normalization unchanged. `RANK_OPTIONS` is already
  used from `companion-backend` (`mobalytics_direct.rs`).
- `trends.rs` — `valid_rate` closure in `opgg_api_trends` (144/122/140/
  143/149): the finite `0.0..=1.0` fraction filter previously written twice
  (metric series and game-length series) is now one closure used by both.
  The `average` field was intentionally left unvalidated: adding a filter
  there changes output values (rule 4), so that half of 122/140 is not
  implemented.
- `trends.rs` — `api_trends_with_context` helper (118 and cluster
  123/126/127/128/129/135): the MODES branch (ARAM fallback) and the SR
  branch of `fetch_champion_trends` both called
  `checked_opgg_api_trends` and then attached the identical
  `trends_context(...)`; both now call the helper with their own
  position/tier/region arguments. The test-side manual construction in
  `trends_come_from_a_fresh_cached_build_of_the_same_population` was kept
  unchanged on purpose: it is the independent oracle for that test.
- `trends.rs` — `build_trends` doc (108): added the lock-order sentence
  (callers hold the trends key lock, this takes the build key lock second;
  never reverse). Verified against both call sites in
  `fetch_champion_trends`, which hold `source_lock(&key)` while calling
  `build_trends`.
- `trends.rs` tests — `aram_raw_fixture()` helper (114): replaces three
  identical `include_str!` fixture loads
  (`provider-opgg-diana-aram-live.json`) in `aram_api_trends_*`,
  `trend_identity_*` and `trends_come_from_a_fresh_cached_build_*`.
  Same fixture path, same unwrap.

## Deleted tests

none

## Cross

- Finding 1 (legacy `auto:v3:ddg` reader in `current_patch`, `resolver.rs`):
  verified there is no production writer of `auto:v3:ddg` (the only
  `cache_put` of that key is the test seed in `deeplol.rs`,
  `version_list_fetch_failure_does_not_extend_freshness`). Central fix:
  delete the first `if let` block in `current_patch` in `resolver.rs` and
  change that deeplol test to seed `VERSION_LIST_KEY` freshness behaviour
  instead of the legacy single entry (or drop the `current_patch` legacy
  assertion there).
- Finding 2 (`is_tier` bool): replace the bool with a two-variant enum in
  `normalize.rs` (`candidate_compatible`), `resolver.rs`
  (`candidate_score`, `choose_candidate`, `auto_cached`) and the
  `tier_list.rs` callers (`fetch_tier_list`). `normalize.rs` is not owned.
- Finding 19 (`donor_compatible` vs `same_population`): add a shared
  `population_matches(left, right, fields)` helper in `normalize.rs`
  (same_population passes the 7-field list incl. `tier`, donor the 6-field
  list without it), have both call it. `normalize.rs` is not owned.
- Finding 86 (`fetch_tier_list` visibility): narrow the definition in
  `tier_list.rs` to `pub(crate)` and change
  `pub use tier_list::fetch_tier_list;` to
  `pub(crate) use tier_list::fetch_tier_list;` in
  `recommendations/mod.rs`. Verified the only caller is `inproc.rs` in the
  same crate; the app reaches it via the IPC command name only.
- Finding 105 (`http()` visibility): narrow `http()` in `transport.rs` to
  `pub(crate)` and change `pub use transport::http;` to
  `pub(crate) use transport::http;` in `recommendations/mod.rs`. Verified
  all callers are inside `companion-backend` (`crate::recommendations::http()`).
- Finding 107 (`trends_tier`/`trends_slug` placement): move both functions
  from `trends.rs` to `recommendations/mod.rs`; all callers resolve them
  via `super::*`, so no caller edits are needed. `mod.rs` is not owned.
- Finding 110 (champion-id-less OP.GG HTML scrape path): rule-5 protected
  (`opgg_champion_trends`, `parse_opgg_trends`). Verified no product sender
  passes `champion_id = None`: core `trends::fetch_args` requires an i64
  id and the app trends page always sends `Some(...)`. Removal is central
  handling (also touches the IPC Option shape), not an owned-path edit.
- Finding 116 (`json_array_at` scanner copy in `season_archive.rs`):
  extract the scanner once into `normalize.rs` as `pub(super)` and call it
  from both `season_archive.rs` and `trends.rs`. The trends side is part of
  the rule-5 protected fallback, hence central.
- Finding 120/148 (slug-candidate loops): the copies live in `opgg.rs`
  (not owned) and the trends caller is rule-5 protected; centralize the
  loop in `opgg.rs` (e.g. one `first_ok_slug` helper over
  `slug_candidates`) outside this ticket.
- Finding 125/131/134/150 (key-value start search in `data_arrays` /
  `json_number`, double iteration in `parse_opgg_trends`): rule-5 protected
  OP.GG HTML fallback; any extraction (e.g. a `value_start` helper with an
  explicit break/continue distinction for `data_arrays`) is central
  handling.

## Bugs

- Finding 93 (`transport.rs`): `http_failure` maps unlisted statuses
  (everything outside 403/404/422/429/5xx, e.g. 401) to `"http-error"`.
  `provider_request` then bails with `"{reason}: cooldown until {until}"`.
  `failure_reason` keyword-scans for known reasons, and `"http-error"` is
  not in its list, so a cooldown-refused request is reported as
  `"schema"`. Trigger: any provider response with an unmapped status
  followed by another request to the same key inside the cooldown.
  Effect: wrong `reason` in diagnostics/provider failure payloads. Fix
  would change reason strings (behavior), so not implemented here (rule 4).
- Finding 151 (`trends.rs`, SR branch of `fetch_champion_trends`): the SR
  branch `cache_put`s every `Ok` result, including
  `unavailable_trends(...)` produced by `opgg_api_trends` when all metric
  arrays are empty. The MODES branch guards with
  `status == "available"` before caching; the SR branch does not, and the
  stale-cache fallback only runs on `Err`. Trigger: op.gg API returns
  empty trends once -> the unavailable payload is cached fresh and a
  previously cached good series (even stale) is overwritten/lost.
  Effect: Trends tab shows unavailable with no series to fall back to
  until the fresh TTL expires. Fix would change caching behavior
  (rule 4), so not implemented here.

## Checks for the orchestrator

- `scripts/gates.sh rust` (cargo fmt --check, clippy -D warnings, cargo
  test in both workspaces) — in particular `companion-backend` for the
  recommendations module; the new helpers are `pub(super)` in
  `resolver.rs` and consumed from `synergies.rs` via `super::*` (same
  pattern as the existing `source_lock`), and `trends_tier` now references
  `companion_core::champs_model::RANK_OPTIONS`.
- `npm run verify` is not required for these backend-only changes per
  CLAUDE.md (Rust-only change), but the backend unit tests that pin cache
  keys and trends shapes (`recommendations` tests in resolver/synergies/
  tier_list/transport/trends) should be green; several tests build
  `:failure` keys and now go through `failure_key`.
- Confirm no `unused` warnings for the new consts/helpers in the
  feature-less build (all are used: `FAILURE_TTL_SECS` 2x,
  `DEGRADED_RECHECK_SECS` 1x, `CONTEXT_MATCH_FIELDS` 3x, each key helper
  at least once).
