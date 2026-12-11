# B-be-03 report

Owned paths edited: `crates/companion-backend/src/fetch.rs` and
`crates/companion-backend/src/game_watcher.rs`. No fixture file, no
`game_context.rs`, and no file outside the owned paths was edited.
`git diff --stat` for the owned source files: fetch.rs 23+/6-, game_watcher.rs
240+/320- (includes the deletions of the duplicated blocks and the deleted
test helper).

## Done

- `fetch.rs` — visibility (findings 12/13/16): `ReqwestFetch`, `ReqwestFetch::new`,
  `get_with_retry`, `get_json` narrowed `pub` → `pub(crate)`. Proof: repo-wide
  search shows callers only in `inproc.rs`, `image_cache.rs`, `static_data.rs`
  (same crate). `Fetch`/`FetchError` stay `pub` because
  `crates/companion-backend/tests/{item_freshness,static_data,warm_fallback}.rs`
  import `companion_backend::fetch::{Fetch, FetchError}`. `MAX_ATTEMPTS` and
  `days_from_civil` were already `pub(crate)` with same-crate callers only.
- `fetch.rs` — `get_with_retry` (11): `last_error.expect(...)` replaced by an
  `if let Some(error)` pickup. Identical behaviour on every reachable input:
  `wait` is derived from `last_error` (`retry_at()`), so `wait > MAX_RETRY_WAIT`
  implies `last_error` is `Some`; only the unreachable panic differed.
- `fetch.rs` — test added (14): `an_imf_fixdate_parses_to_its_epoch_second`
  pins `parse_http_date("Sun, 06 Nov 1994 08:49:37 GMT")` to 784_111_777 epoch
  seconds and rejects 31 Apr and a missing GMT suffix. Deterministic, no clock.
- `game_watcher.rs` — visibility (38/131): `fetch_profile`,
  `fetch_match_detail`, `fetch_match_timeline`, `fetch_summoner_search`,
  `fetch_foreign_profile` `pub` → private (only the `get_*` wrappers in the
  same file call them; `fetch_match_timeline` is also called by same-file
  tests). `get_profile`, `get_match_detail`, `get_match_timeline`,
  `search_summoner`, `get_profile_for`, `get_season_ranks`, `get_collection`,
  `get_collection_asset`, `run`, `WatcherLcu` `pub` → `pub(crate)` (only
  `inproc.rs`/`startup.rs`/`lcu_client.rs`, same crate).
  `parse_match_timeline`, `parse_summoner_search`, `lcu_fetch`,
  `lcu_detail_fetch` `pub(crate)` → private (same-file callers and tests only).
  Deliberately unchanged: `in_game` stays `pub` (`companion-win/src/win_overlay.rs`
  calls `companion_backend::game_watcher::in_game` across crates);
  `emit_status`, `lcu_auth`, `lcu_idle_backoff`, `spawn_history_sync`,
  `live_poll_backoff` stay `pub(crate)` (called from `lcu_client.rs`,
  `live_client.rs`, `host.rs`, `hold_keys.rs`); `import_runes`/`import_spells`
  stay `pub` (never-touch LCU write path, rule 5).
- `game_watcher.rs` — credential clone (51–58): new `cloned_lcu(state)` helper;
  all 11 `current_lcu.lock_recover()` clone blocks replaced. The lock is held
  only during the clone (the helper returns the owned clone), and every call
  site keeps its previous `None` handling (`Value::Null`, `cached()`,
  `json!([])`, `json!({})`, `ok_or("LCU nicht verbunden")`, `Transient`).
  Post-edit grep: exactly one `current_lcu.lock_recover()` remains, inside the
  helper. The local `lcu_fetch`/`lcu_detail_fetch` are now private (see above).
- `game_watcher.rs` — mastery fallback (67): new `mastery_list(lcu, summoner_id)`
  (new endpoint only counts when its answer is an array, else the old endpoint),
  used by `fetch_profile` and `fetch_foreign_profile`. Same endpoints, same
  order, same join3 polling. The third copy in `loadscreen_manager.rs` goes
  through a `request` closure with `current()` cancellation checks between the
  calls, so it is not the same code and was left alone.
- `game_watcher.rs` — Null→None wrappers (60): new `null_to_none(value)` helper
  used by `get_match_detail`, `get_match_timeline`, `search_summoner`,
  `get_profile_for`. `get_profile` keeps its explicit match because it records
  rank snapshots on success. The wrappers themselves stay: `inproc.rs`
  dispatches the commands through them (deleting them is CROSS work, see below).
- `game_watcher.rs` — season ranks (59/110): new `queue_key`, `placed_tier`,
  `placed_division` helpers used in `fetch_profile` (queue key),
  `parse_season_ranks` (current + previous-season tier/division) and
  `older_season_ends_from_history` (tier/division). Each predicate is the exact
  previous boolean expression. `ranked_queue` was not reused: its output shape
  (`tier`, `division`, `lp`, `prevSeasonEnd*`) differs from the season-row
  shape (`queue`, `season`, `tier`, `division`, `wins`, `losses`, `current`).
- `game_watcher.rs` — CDragon metadata (62): the fetch/cache body was already
  shared via `cdragon_meta` (skin/ward/icon/emote). The base URL literal,
  written five times, is now `CDRAGON_DEFAULT_BASE` plus `cdragon_url(file)`;
  `cdragon_meta` takes an owned `String` (four callers, all in this file) and
  `cdragon_asset_url` formats from the same constant. Produced URLs are
  byte-identical (pinned by the existing `cdragon_asset_url_maps_and_lowercases`
  test).
- `game_watcher.rs` — inventory fallback loops (63): `first_skins_inventory`
  and `first_id_inventory` merged into generic `first_non_empty(lcu, paths,
  parse)`; skins pass a closure returning `(list, total)` only for a non-empty
  list, the ID inventories pass `non_empty_ids`. Endpoint order and
  first-non-empty-wins semantics unchanged.
- `game_watcher.rs` — skin entries (85): new `skin_entry(skin_id,
  Option<&meta>)` used by `catalog_from_meta` (`Some(m)`, rarity always, as
  before) and `collect_skin_entries` (`meta.get(...)`, rarity/name/chromas
  only when metadata exists, as before). Note the two skip rules stay separate:
  catalog skips `isBase`, inventory skips `skin_id % 1000 == 0`, unowned and
  duplicates.
- `game_watcher.rs` — collection assembly (125): the assembly tail of
  `get_collection` extracted to `assemble_collection(skins, catalog, icons,
  wards, emotes)` (missing/empty section ⇒ key omitted, same insert order and
  the same catalog gate via `Option`). The tests' duplicated
  `assembled_collection` helper was deleted; `collection_answers_are_the_fixtures_of_the_ipc_crate`
  now feeds the same inputs through the production `assemble_collection`
  (catalog `Some(...)` for the full answer, `None` offline — same fixtures).
- `game_watcher.rs` — backoff formulas (108): new
  `backoff_ramp(streak, streak_cap, base, cap)`; `lcu_idle_backoff` =
  (60, 5, 30), `live_poll_backoff` = (15, 1, 5). Streak capped before the
  multiply exactly as before; the existing tests pin both ramps including
  `u32::MAX`.
- `game_watcher.rs` — `get_collection_asset` (119): removed the redundant
  inner `use base64::Engine;` (the crate-level import at the top of the file is
  used) and the `let _ = &backend;` line; the parameter is renamed `_backend`
  and stays positional for `inproc.rs`. The final `collection_asset_url_allowed(resp.url())`
  check was kept: it is the post-redirect guard after `error_for_status`, not
  a duplicate of the pre-request check in effect (the policy check per hop is
  already pinned by `collection_asset_redirect_target_on_another_host_is_rejected`).
- `game_watcher.rs` — docs (45): `fetch_foreign_profile` doc now says "last 100
  matches" (the code calls `fetch_matches_window(..., 100)`).
- `game_watcher.rs` — docs (46): the false sentence "The streak cap of 60
  matches the 30 s target cap exactly" is gone; `backoff_ramp` now states the
  cap only bounds the arithmetic and 30 s is reached at a streak of 15
  (`5 * (1 + 15/3) = 30`).
- `game_watcher.rs` — docs (47): the four `invoke("...", {...})` doc lines
  replaced with command-call wording (the dispatch is `CommandName` over
  `inproc`, not a Tauri `invoke`).
- `game_watcher.rs` — docs (48): four comments claiming `lcu_get` does not
  check the HTTP status corrected. `lcu_get` (`lcu_client.rs:874`) applies
  `.error_for_status()`, so non-2xx yields `None`; the
  participants/frames/puuid presence checks are now described as body guards
  on top of that.
- `game_watcher.rs` — docs (127): `fetch_match_timeline` doc now states that
  cache read/write errors are ignored on purpose (best-effort cache must never
  fail a good answer). Comment only; behaviour was already silent-ignore.

## Deleted tests

None. One test *helper* was deleted: `assembled_collection` in the
`game_watcher.rs` tests (its two call sites now call the production
`assemble_collection`; no assertion changed). No test was deleted, skipped or
weakened. One test was *added* in `fetch.rs`
(`an_imf_fixdate_parses_to_its_epoch_second`, finding 14).

## Cross

- Finding 26 cluster (game_context shim): delete `game_context.rs`; remove
  `pub mod game_context;` from `crates/companion-backend/src/lib.rs`; repoint
  the callers in `lcu_client.rs` (mode_with_map, role), `live_client.rs`
  (role, mode_with_map), `match_history.rs` (mode), `mobalytics_direct.rs`
  (role), `profile_parser.rs` (role, normalize) to `companion_core::context`
  (`role` is `canonical_role` there; `normalize` becomes
  `serde_json::to_value(normalize_context(input))`). Two of those files are
  never-touch, so this is central work.
- Finding 36 cluster (DetailFetch): keep a single enum in `match_history.rs`
  (`pub enum DetailFetch`), let `lcu_client::lcu_detail_fetch` return it
  directly, and delete the 1:1 bridge match in `WatcherLcu::fetch_detail` in
  `game_watcher.rs`. `lcu_client.rs` is never-touch; central handling.
- Finding 39 cluster (parser tests): move the `profile_parser` tests out of
  `game_watcher.rs` tests into `profile_parser.rs`: `profile_matches_sorted_newest_first_and_mapped`,
  `profile_matches_omits_missing_fields_but_computes_cs`,
  `profile_matches_skips_games_without_own_participant`, `profile_matches_capped_at_50`,
  `profile_matches_empty_when_no_games_array`, `profile_matches_carries_game_id_when_present`,
  `match_detail_maps_full_contract`, `match_detail_omits_missing_fields_without_panic`,
  `ranked_queue_omits_unranked_and_na_division`, `ranked_by_queuemap_maps_solo_and_flex`,
  `mastery_top5_sorts_by_points_and_caps`, `foreign_profile_maps_full_contract`,
  `foreign_profile_omits_missing_sections_without_panic` (plus their `game()`
  helper). The timeline tests stay: they test the local `parse_match_timeline`.
- Finding 82/95 (`assert_ipc_fixture`): byte-identical copies in
  `game_watcher.rs` tests and `match_history.rs` tests. Merge needs a shared
  backend test-helper location (companion-backend has no `tests/common/` and
  unit tests cannot import integration-test helpers) or editing
  `match_history.rs` with a `#[cfg(test)] pub(crate)` helper. Creating a new
  file was forbidden for this ticket.
- Finding 23: the arena fixture `include_str!` preamble is repeated in
  `recommendations/resolver.rs` (two tests) and `recommendations/normalize.rs`;
  extract a test helper there (non-owned files).
- Finding 116: publish the CDragon latest base from `companion-core`
  (`assets_url.rs` has a private `CDRAGON_LATEST` with the shorter value) so
  `game_watcher.rs` can reuse it instead of its local `CDRAGON_DEFAULT_BASE`;
  `augment_catalog.rs` and `static_data.rs` have their own literals too.
- Findings 60/35 (wrapper removal, optional follow-up): the five Null→None
  `get_*` wrappers could be inlined into `inproc.rs` dispatch, but that file
  is not owned; the bodies now share `null_to_none` instead.

## Bugs

None verified. Two candidate defects were checked and are not bugs as stated:

- Finding 10 (double Retry-After cap check in `get_with_retry`): the
  pre-sleep check and the post-error check guard different moments; with a
  backward SystemTime jump between storing the error and the next iteration
  the remembered wait can grow past the cap, so the pre-sleep check is not
  dead. Not changed (the `expect` next to it was still simplified, #11).
- Finding 44 (clone in `merge_match_pages`): source values are borrowed out of
  the freshly fetched page via `pointer(...)`; the clone copies entries of an
  already-owned page that is then dropped. No correctness issue.

Verified-not-implemented behaviour items (rule 4): findings 40, 41, 42 ask for
parallel/reordered requests in `get_season_ranks`, `get_collection` metadata
and the profile page window — request order and timing are observable, so they
stay serial (verdict NOCHANGE).

## Checks for the orchestrator

No builds, tests, linters or formatters were run (per ticket). Suggested gates:

1. `cargo fmt --all -- --check` (root workspace) and in `crates/companion-app`;
   a few `pub(crate) async fn get_collection_asset(_backend: ...)` and long
   helper signatures may need rustfmt touches.
2. `scripts/gates.sh rust` (fmt, clippy `-D warnings`, tests in both
   workspaces). Watch specifically for: unused-import warnings after the
   visibility narrowing, `dead_code` on the narrowed-private helpers, and the
   `id_inventory` closure replacement (`non_empty_ids` fn item).
3. Backend unit tests of `game_watcher` (collection fixtures, backoff ramps,
   timeline, season ranks) and `fetch` (new `an_imf_fixdate_parses_to_its_epoch_second`).
4. `crates/companion-backend/tests/lcu_write_guard.rs` still passes (it pins
   `lcu_post`/`lcu_delete`/`lcu_patch` confined to `game_watcher.rs`; those
   items were not touched, but `import_runes`/`import_spells` bodies changed
   above the write calls only in credential reading).
5. `npm run verify` only if the orchestrator wants the full gate; no frontend,
   IPC, storage-key, golden or snapshot surface was touched, and no fixture
   file changed, so the preview suite should be unaffected.

Verdict counts: DONE 21, ALREADY 1, FALSE 5, RULE 9, CROSS 6, NOCHANGE 11,
DUP 80, BUG 0 (total 133).
