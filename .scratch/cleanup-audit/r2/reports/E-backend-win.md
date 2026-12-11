# E-backend-win — report

Verdicts: 241 rows (217 CROSS + 24 BUG, counting the duplicated C-app-05 #66
twice as listed): **64 DONE, 1 ALREADY, 176 SKIP**. Per-row verdicts with
reasons: `.scratch/cleanup-audit/r2/verdicts/E-backend-win.tsv`.

## Done

### Test-only production API (new `test-support` feature on companion-backend)

- Feature added (`[features] test-support = []` + self dev-dependency, the
  companion-core/companion-overlay pattern); feature-less lib build is
  warning-free.
- Gated `#[cfg(any(test, feature = "test-support"))]`: `EventBus::subscribe`
  (B-be-02 #124), `HeadlessHost`/`NoWindow`/`InProcBackend::headless`
  (B-be-04 #82), `startup::init_storage` (B-be-13 #59), `static_data::item_db`,
  `static_meta`, `item_db_load`, `static_meta_load`,
  `VersionsCache::versions`, `clear_version_cache`, `clear_evidence_cache`
  (B-be-14 #7/#59/#60/#61). `item_db_reply`/`static_meta_reply`/`failure_text`
  stay `pub`: production `answer_of` calls them, so they are not test-only.
- Deleted instead of gating: `command_args::CatalogCall` + `catalog_args`
  (B-bet-01 #1, resolves B-be-02 #80) — see Deleted tests.

### Storage reads (one `app_state` query)

- `Storage::raw_app_value` + `Storage::read_app_state_string` in storage.rs;
  migrated `data_dragon::ui_locale`, `inproc::stored_locale`,
  `jungle_tracker::read_value` (query layer only, JSON parse kept),
  `scoreboard_probe::stored`, `riot_api::app_state_value` (both callers),
  loadscreen calibration read (B-be-02 #91/#100, B-be-04 #89, B-be-07 #33,
  B-be-14 #83, B-be-12 #159).
- Shared `memory_storage()` test helper in storage.rs; deleted the
  match_history copy (B-be-07 #169, B-be-14 #101).

### Capture (augment_capture)

- `Capture::start` deleted; jungle calibrate, relic `View::start` and
  augment-overlay `Vision::start` now call `start_with` with their own
  geometry (B-be-01 #3). `borderless` parameter removed from
  `start_with`/`start_inner` and every caller; the request is always made
  (B-be-01 #19). `locate()` (find_game + geometry) added and adopted in
  jungle `calibrate_once`, relic `observe_loop`, scoreboard `capture`
  (B-be-01 #12; sites with a foreground check in between unchanged).

### Provider / recommendations plumbing

- `mode_variant` dropped from `champion_tiers`; `fetch_champion_augment_tiers`
  wrapper deleted; in-process caller passes `&a.mode` and still binds (reads)
  `modeVariant` so a wrong type is refused as before (B-be-01 #99/#111).
- `get_augment_selection_snapshot` forwarder deleted; inproc serializes
  `snapshot_typed()` directly (B-be-01 #79).
- Narrowed to `pub(crate)`: `fetch_mayhem_augments`, `fetch_tier_list`,
  `transport::http` (+ mod.rs re-exports) (B-be-09 #146, B-be-11 #86/#105).
- `trends_tier`/`trends_slug` moved to `recommendations/mod.rs` (B-be-11 #107).
- `population_matches` shared helper; `same_population` and
  `donor_compatible` delegate (B-be-11 #19).
- `is_tier: bool` replaced by `CandidateKind::{Build, TierList}` in
  normalize/resolver/tier_list/trends and all test call sites (B-be-11 #2).
- Legacy `auto:v3:ddg` reader deleted from `current_patch` (B-be-11 #1).
- Stale marking via `cache_get_stale_marked` at resolver `stale_if_compatible`,
  tier_list and trends SR fallback; synergies keeps its `!fresh` logic
  (B-be-10 #137).
- `normalize::f` renamed `rate_value` everywhere (B-be-10 #78);
  `patch_number` published `pub(crate)` (+ re-export) and used by
  `v5_game_duration_secs` (B-be-12 #122); `match_history::count_for`
  `pub(crate)` and used by the backfill total (B-be-12 #118);
  `FetchError::retry_at` `pub(crate)` and used by static_data (B-be-14 #25);
  remaining inline epoch pattern in augment_provider tests uses
  `recommendations::now_secs` (B-be-10 #11).

### Jungle

- `compute_bounds`/`compute_side` take `f64` scale; unreachable
  `DEFAULT_SCALE` fallback and its test case removed (B-be-04 #140).
- One `Sighting`: vision struct deleted, `jungle_vision` re-exports the
  estimator type (now `pub` + `PartialEq`); tracker field-copy removed
  (B-be-05 #8, B-be-06 #105).
- One 0.35 source: estimator `CONF_FLOOR` deleted; collapse uses
  `jungle_vision::MIN_CLASSIFICATION_CONFIDENCE` (B-be-05 #34, B-be-06 #114).
- `From<ObjectiveFacts> for JunglerFacts` in the estimator; tracker `facts()`
  spreads it (B-be-05 #88).
- `jungle_route` SystemClock delegates to `jungle_tracker::unix_ms`
  (identical saturating semantics; the bridge copy stays, never-touch)
  (B-be-05 #108, partial).

### Small dedups and visibility

- `game_watcher` collection encode uses `image_cache::encode_base64`
  (B-be-04 #73).
- `local_http` `url_encode` re-export deleted; game_watcher and
  loadscreen_manager import `crate::url::url_encode`; module narrowed to
  `pub(crate)` (B-be-07 #63, B-be-14 #152).
- `WindowState::hidden` is `pub(crate) const fn`; host fake `FRESH` const
  replaced (B-be-09 #33). `RectPx::bounds()` added; `target_monitor_bounds`
  uses it (B-be-08 #165). `OnceLatch::is_set()` added;
  `publish_fullscreen_hint` reads it instead of inverting try_emit/reset
  (B-be-08 #169). `#[cfg_attr(not(windows), allow(dead_code))]` on
  `scoreboard_probe` (B-be-12 #170).
- False `lcu_get` status comments fixed where they stand in current code
  (participants/frames guards, summoner-search doc) (B-sens-01 #15).
- Test moves: idle-LCU-status test host.rs → game_watcher.rs (B-be-04 #49);
  13 profile-parser tests + `game()` helper game_watcher.rs →
  profile_parser.rs (B-be-03 #39; the `summoner_search` tests stayed in
  game_watcher because the function lives there).
- `assert_ipc_fixture` single `#[cfg(test)]` copy in lib.rs `test_support`;
  both module copies deleted (B-be-03 #82).

## Bug fixes

Each with a test written first (all first-batch and second-batch tests
failed before the fix, passed after):

- B-be-07 #1 — live loadscreen rows never carried `prevTier`: the ranked
  patch now maps `previousSeasonEndTier -> prevTier` (omitting
  NONE/UNRANKED/empty like `ranked_queue`). Test:
  `loadscreen_player_patch_carries_the_previous_season_tier`.
- B-be-09 #58 — `parse_match_detail` dropped the participant icon: it now
  emits `profileIconId > 0` from the identity, like the DB path. Test:
  `match_detail_carries_the_identity_profile_icon`.
- B-be-09 #59 — `parse_mastery_top5` capped before filtering: filter first,
  then `take(5)`. Test: `mastery_top5_filters_missing_champion_before_the_cap`.
- B-be-09 #109 — late items used array-only `ids_vec`: `push_unique_ids` now
  uses `blitz_ids` (CSV or array). Test: `late_items_accept_csv_and_array_item_ids`.
- B-be-10 #54 — numeric `metadata.population` was read as string and always
  fell back: carried as decimal text. Test:
  `source_context_keeps_a_numeric_population`.
- B-be-11 #93 — cooldown bail `"http-error: ..."` classified as `schema`:
  `failure_reason` now knows `http-error`. Test:
  `cooldown_http_error_keeps_its_reason`.
- B-be-12 #163 — `itemdiff_v1="false"` disabled the probe but not the panel:
  `refresh_preferences` now reads the switch via core `read_switch(_, true)`.
  Test: `itemdiff_false_enables_the_probe_like_the_overlay_switch`.
- B-be-12 #166 — missing HUD churned generation and republished a cleared
  payload per poll: a missing rect now compares as the stored default rect
  and the reset runs only on the key/scale transition. Test:
  `a_missing_hud_resets_once_and_then_stays_quiet`.
- B-be-04 #78 — a failed cache write failed a successful icon fetch:
  `image_cache::get` ignores the store error (cache is best-effort). Test:
  `a_failed_cache_write_does_not_fail_the_fetch`.
- B-be-04 #134 — `storage_initialize` timed out without rechecking after
  the final sleep: one `init_verdict` (ready/pending/failed) now decides
  every round plus a final recheck. Test:
  `storage_init_verdict_distinguishes_pending_ready_and_failed`
  (compile-failing before the helper existed).

## Deleted tests

Deleted with the `catalog_args`/`CatalogCall` oracle (B-bet-01 #1). Proof
they exercised nothing else: every assertion in the four tests called only
`catalog_args(cmd, &args)`/`call()` — the deleted binder copy — while
production binds through `bind()`/`CatalogArgs`; repo-wide grep found no
other caller of either item. The end-to-end contract (same refusal text
through the in-process backend) is kept by the repointed
`the_in_process_backend_refuses_the_same_arguments_with_the_same_text`.

- `the_status_flag_binds_omitted_null_false_and_true`
- `the_fallback_flag_is_checked_after_the_status_flag`
- `a_status_flag_of_another_type_is_an_argument_error`
- `a_wrong_locale_is_named_before_a_wrong_status_flag`

No other test was deleted or weakened. Renamed (behavior removed):
`bounds_floor_the_scale_and_default_when_absent` →
`bounds_floor_the_scale_and_reject_unusable_scales` (the None case no
longer exists).

## Skipped

Grouped by reason; per-row reasons are in the TSV. 176 SKIP total.

- **Outside owned paths (settled crates):** rows whose exact change needs
  companion-core, companion-ipc or companion-app (pub consts/accessors in
  core, IPC payload/Default changes, app call sites, Cargo metadata in app
  crates) — e.g. A-core-07 #24/#122, A-ipct-01 #12/#15 (fixture lives in
  ipc), and the core-side rows (B-be-05 #68/#90/#109/#120, B-be-07 #125/#171,
  B-be-12 #13/#39/#86, B-be-13 #65, B-be-14 #41/#135).
- **Never-touch / rule 5 / sensitive files:** native bridge and bridge_frame
  rows, shell-window layer (OverlaySwitch/LoadscreenSwitch/NoWindow/
  NoShellWindow), OP.GG trends HTML fallback pieces, BOOTS_IDS lists,
  `js_round`, payload-shape rows (`total`, truncated flag, Hud nulls),
  and rows whose fix must edit lcu_client.rs/live_client.rs/hold_keys.rs/
  game_config.rs/win_overlay.rs (DetailFetch merge, game_context shim,
  cached_game_config, TTL-to-live_client, hold_keys cfg gate, twins).
- **BUG rows failing rule 4:** excluded files (B-sens-01 #4 in
  lcu_client.rs); performance/concurrency/design (image_cache sync fs,
  static_data sync fs + serial loads + temp-name race, backfill pacing);
  no deterministic fail-first unit test (catalog cap B-be-01 #47 and
  trends cache B-be-11 #151 and blitz AUTO B-be-09 #147 all need live
  HTTP with no injection seam); product/payload decisions (riot backfill
  error reporting #97/#100/#101, DB-error default #174).
- **Semantics differ, merge would change behavior:** foreground/geometry
  revalidation helper (B-be-06 #2, per-site error contracts), spawn-once
  helper (B-be-06 #37, per-observer failure handling), versions.json
  routing (B-be-06 #20/B-be-14 #12, per-caller filter/TTL semantics),
  item prices via ItemDb (B-be-06 #11, version-pin errors).
- **Not reached (fully owned, follow-up):** CatalogName.key removal,
  LoadingState.active/Lcu-field refactors, shell_commands param/wrapper
  batch, item_db_answer options struct, trends queue parameter,
  match-history path builder, profile assemble + mastery helpers, flood-fill
  extraction, evict-oldest helper, OnceLatch swap sites, HTTP singleton
  helper, atomic-write and bounded-body migrations, tier_label and sort
  comparator dedups, fixture-preamble and gated-write test helpers,
  storage-init latch (poll loop retained; `init_verdict` now centralizes
  its check). Each is listed in the TSV with this reason.
- **Already done (1):** A-core-02 #59 — the backend queue table already
  exists once (`augment_selection::queue_matches` via `Mode::from_queue`).

## Final checks

Run at the end, all with `CARGO_TERM_COLOR=never` and `-j 6`:

- `cargo fmt -p companion-backend -p companion-win` — exit 0
- `cargo clippy -j 6 -p companion-backend -p companion-win --all-targets --all-features -- -D warnings` — exit 0
- `cargo clippy -j 6 -p companion-backend -p companion-win --lib -- -D warnings` — exit 0
- `cargo test -j 6 -p companion-backend -p companion-win` — exit 0
  (782 lib tests passed / 18 ignored, plus integration suites
  1 + 28 + 2 + 3 + 1 + 2 + 32 + 2 + 1 + 10 passed, 0 failed everywhere;
  864 passed total)

## Open risks

- companion-app was not compiled here (not an allowed command for this
  ticket): visibility narrowings/gatings were grep-verified against
  companion-app/companion-overlay/companion-win (no external readers of
  `headless`, `init_storage`, the static_data wrappers, `local_http`, or
  the narrowed recommendation functions were found), but only the app
  workspace build proves it. Run `scripts/gates.sh rust` / the app-crate
  clippy+test as the binding check.
- B-be-11 #1 behavior change: a persisted legacy `auto:v3:ddg` entry is no
  longer read by `current_patch`; caches holding only that entry now fall
  through to the version list (intended by the row: no production writer
  exists).
- B-be-12 #163 behavior change: a stored `itemdiff_v1="false"` now enables
  the probe, matching the overlay's canonical switch reading.
- B-be-04 #134: the wait loop now performs its checks after each of the
  1200 sleeps plus one final verdict (same sleeps, one extra check).
- Test moves (#39/#49) keep test names identical; the four
  `summoner_search` tests returned to game_watcher because the function
  under test lives there.
