# D-trends report

## Analysis

Call graph of `fetch_champion_trends` before the change (all in
`crates/companion-backend/src/recommendations/trends.rs` unless noted):

- Ranked (Rift) path, `champion_id == None` only:
  `opgg_champion_trends` (was :316) → `get_text` (page fetch, via `super::*`) →
  `parse_opgg_trends` (was :242) → `json_number` (was :123),
  `data_arrays` (was :88) → `json_array_at` (was :45),
  `normalize_patch_series` (was :167) → `trend_rate` (was :152) / `trend_rank` (was :160),
  `normalize_game_length` (was :191) → `trend_rate` / `trend_rank`,
  `take_series_near` (was :219); plus `slug_candidates` (via `super::*`, page URLs)
  and `opgg_role_population` (was :295, extra `get_json` population request).
  Verified by grep over the file: every one of these names occurred only in that
  chain and in the three parser unit tests plus the ignored live test. None is
  used by `opgg_api_trends` (it has its own inline `valid_rate`), `build_trends`,
  the Lolalytics Arena path, or the cache helpers.
- Kept paths: `opgg_api_trends` / `checked_opgg_api_trends` /
  `api_trends_with_context` / `trends_context` (OP.GG API), `build_trends`
  (fresh cached build), `crate::lolalytics_direct::trends` (Arena),
  `unavailable_trends` (Mayhem / empty API series),
  `trends_cache_key` / `validate_trend_champion` / `cached_trends` (cache).

Evidence that the fallback is dead in the product:

- `crates/companion-core/src/trends.rs:228` — `FetchArgs.champion_id: i64`
  (non-optional); built at :237 from a context that only exists with an id
  (:127-128 returns early otherwise).
- Only caller of the backend function: `crates/companion-backend/src/inproc.rs:466-474`,
  forwarding `a.champion_id` from the wire args; re-exported at
  `crates/companion-backend/src/recommendations/mod.rs:90`. Public signature
  kept unchanged, per ticket.
- Repo-wide grep (crates `src`+`tests`, `tests/preview`, `tools`) for
  `parse_opgg_trends|opgg_champion_trends|opgg_role_population|json_array_at|data_arrays|json_number|take_series_near|normalize_patch_series|normalize_game_length|trend_rate|trend_rank|trends_parser_|live_champion_trends`
  after the edit: the only remaining hits are comments/fixtures in
  `crates/companion-ipc/tests/trends.rs` (see "Needs the orchestrator").

Simplification check (ticket item 5): after the new missing-id rejection, every
remaining internal caller passes a proven `Some(id > 0)`, so inside this file
`trends_cache_key`, `validate_trend_champion`, `cached_trends`,
`checked_opgg_api_trends`, `api_trends_with_context` and `build_trends` now take
plain `i64`. Cache-key strings for real ids are byte-identical to before
(`Some(131)` formatted as `131` before via `unwrap_or(0)` on the `Some` arm, and
`{champion_id}` now); the `None → 0` key segment existed only for the fallback
namespace, which is gone. `crate::lolalytics_direct::trends` (outside owned
path, `crates/companion-backend/src/lolalytics_direct.rs:773`) still takes
`Option:i64` and is now called with `Some(champion_id)` — unchanged there.

## Done

File changed (only owned path): `crates/companion-backend/src/recommendations/trends.rs`
(891 → 506 lines, net −385; ≈420 lines removed, ≈35 added).

- Deleted the OP.GG HTML fallback and everything only it used:
  `json_array_at`, `data_arrays`, `json_number`, `trend_rate`, `trend_rank`,
  `normalize_patch_series`, `normalize_game_length`, `take_series_near`,
  `parse_opgg_trends`, `opgg_role_population`, `opgg_champion_trends`.
  No imports became unused (`use super::*`, `Backend`, `json`/`Value` are all
  still used by the kept paths).
- `fetch_champion_trends` signature unchanged
  (`champion_id: Option:i64`). New guard at the top, in the style of the former
  `id ≤ 0` check: `Some(id > 0)` unwraps to the local `i64`; `Some(_)` →
  `Err("context-mismatch: invalid champion ID")` (unchanged message);
  `None` → `Err("context-mismatch: missing champion ID")`, returned before
  slug/role handling, cache lookup or any network call, on the Rift path and
  on the ARAM/ARENA/MAYHEM paths alike.
- Ranked path: the `else { opgg_champion_trends(...) }` branch is gone; a cache
  miss now goes straight to `opgg_fetch` + `api_trends_with_context`.
- Simplified `Option:i64` → `i64` inside the file for `trends_cache_key`,
  `validate_trend_champion`, `cached_trends`, `checked_opgg_api_trends`,
  `api_trends_with_context`, `build_trends` (including removing the
  `let champion_id = champion_id?;` early return and the now-dead doc sentence
  "Without a champion ID there is no build to match.").
- Doc comment of `fetch_champion_trends` rewritten: the "Callers without an ID
  use the public Rift SSR path" sentence is replaced by the required-id rule.

## Deleted tests

(Tests living in the mutated/renamed test section; all were in trends.rs `mod tests`.)

- `trends_parser_normalizes_all_four_series` — tested only `parse_opgg_trends`.
- `trends_parser_skips_data_blocks_that_do_not_decode` — tested only `parse_opgg_trends`/`data_arrays`.
- `trends_parser_rejects_missing_or_malformed_series` — tested only `parse_opgg_trends`.
- `live_champion_trends_top_and_adc_match_contract` (`#[ignore]`d) — drove only
  `opgg_champion_trends` (the HTML path); verified by reading it: it called
  `opgg_champion_trends(slug, role, ...)` directly and asserted page-scrape-only
  fields (`region`/`tier` written by that fn, population from
  `opgg_role_population`).

Also removed, inside a kept test: the `build_trends(&cache, None, ...)` assertion
in `trends_come_from_a_fresh_cached_build_of_the_same_population` — that `None`
case no longer exists once `build_trends` takes `i64`.

## New or changed tests

- New: `trends_without_a_champion_id_are_rejected_before_any_fetch`
  (`#[tokio::test]`). Builds `crate::inproc::StandaloneParts::default()`
  (same construction `host.rs` tests use), calls the real
  `fetch_champion_trends` with `champion_id: None` for `MID`, `ARAM` and
  `ARENA`, and asserts `Err("context-mismatch: missing champion ID")`. No
  existing invalid-id test existed in this file to model on (the `id ≤ 0`
  rejection was untested here). No network: the guard precedes every fetch.
- Changed (signature follows the `i64` simplification, assertions unchanged):
  `trend_identity_rejects_wrong_raw_and_cached_champions`,
  `trends_come_from_a_fresh_cached_build_of_the_same_population`,
  `arena_rank_changes_reuse_only_the_actual_all_rank_population` —
  `Some(131)`/`Some(2)` arguments became `131`/`2`. Kept tests
  `trends_role_rejects_non_ranked_modes`, `trends_inputs_are_canonical_and_url_safe`,
  `aram_api_trends_keep_mode_and_observed_percent_scale` are untouched.

## Needs the orchestrator

Outside the owned file, the following still describe the deleted fallback.
Exact sentences/locations (orchestrator to edit or accept):

1. `crates/companion-ipc/tests/trends.rs:10-11` (module doc):
   "`parse_opgg_trends` over a page scrape with the rank deltas and the population added the way `opgg_champion_trends` does,"
   — and the fixture it names: `"trends_rift_page.json"` in `FIXTURES` (:22 approx.)
   plus the test `the_page_scrape_has_rank_deltas_and_no_status` (:68) that reads
   `trends_rift_page.json` / `trends_rift_stale.json`. The stale fixture's shape
   is also produced by the kept API path, but its doc provenance is the scrape.
   Decide whether to drop the page fixture/test or re-document it as a pure
   wire-shape oracle (the payload type itself is unchanged by this ticket).
2. `crates/companion-ipc/src/payloads/trends.rs`:
   - :6 "`reason`, and the page scrape without a `status`."
   - :92 "/// The current value of each metric; the page scrape adds the rank deltas."
   - :112 "/// `available`, `unavailable` or `error`; the page scrape has none."
   These describe a producer form that no longer exists; the `Field` members
   (`status`, `summary.rank_delta`) stay valid for the API/cache forms.
3. `crates/companion-backend/tests/contract.rs:181-184` — verified: the
   `FetchChampionTrends` mock args already carry `"championId": 103`; no
   sentence describes the fallback. No change needed.
4. `README.md:411` — verified: "`fetch_champion_trends` | Modusgeprüfte
   Champion-Trends: Rift/ARAM OP.GG, Arena Lolalytics-Tagesreihe; Mayhem
   ausdrücklich nicht verfügbar" does not mention the HTML fallback. No change
   needed (optionally note the id requirement, but the table never promised
   id-less calls).
5. `CHANGELOG.md` — per repo rules an entry is due for this behavior change;
   outside owned paths, orchestrator to add.
6. Formatting: the one-line signature
   `fn checked_opgg_api_trends(raw: &Value, position: &str, champion_id: i64) -> anyhow::Result<Value> {`
   (trends.rs:137, 103 chars) will be re-wrapped by `cargo fmt`; run the fmt gate.
   Suggested checks for the parent: `cargo fmt --all -- --check` (root workspace),
   `cargo clippy -p companion-backend --all-targets -- -D warnings`,
   `cargo test -p companion-backend trends` (module tests incl. the new one),
   plus the ipc trends roundtrip (`cargo test -p companion-ipc --test trends`) to
   confirm item 1 above is cosmetic-only.

## Risks

- Behavioral: any hypothetical caller sending `fetch_champion_trends` without
  `championId` now gets an `Err` instead of scraped Rift series (or
  `unavailable`/context-mismatch answers on the mode paths). In-product the app
  always sends the id (`companion-core` `FetchArgs.champion_id: i64`), and the
  preview mocks (`tools/preview/mock-bootstrap.js:773`,
  `tools/standalone/backend.js:245`) do not reach this backend code. Wire args,
  payload shapes and storage keys are unchanged; the function signature is
  unchanged, so `inproc.rs` needs no edit.
- The new test constructs `StandaloneParts::default()`; that is the same
  construction used by existing backend tests (`host.rs`), but it was not
  compiled here (no-build rule) — parent's test run is the proof.
- Cache keys for id-carrying requests are byte-identical; entries previously
  cached under the id-less (`:0:namespaced`) keys are simply never read again —
  they age out with the cache TTL/epoch, no migration needed.
- `trends_rift_page.json` fixture (item 1) still roundtrips through the payload
  type; only its producer documentation is stale. Removing it is an
  orchestrator decision, not done here (golden/fixture files are off-limits).
