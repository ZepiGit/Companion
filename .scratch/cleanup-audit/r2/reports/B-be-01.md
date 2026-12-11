# B-be-01 report

Owned paths edited only: `augment_capture.rs`, `augment_catalog.rs`,
`augment_overlay.rs`, `augment_picks.rs`, `augment_provider.rs`,
`augment_selection.rs` (all under `crates/companion-backend/src/`).

Counts: DONE 22, ALREADY 3, FALSE 7, DUP 103, RULE 27, CROSS 8, BUG 1, NOCHANGE 9 (= 180).

## Done

- `augment_capture.rs` — `CaptureResult<T, E = String>` → `CaptureResult<T> = Result<T, String>` (#2).
  Proof: repo-wide grep found no `CaptureResult<_, _>` two-parameter use; all uses are
  `CaptureResult<T>` (the only comma inside a use is inside the tuple type argument at
  `CaptureDevice::get`). Module doc (#11) now names the real users (augment overlay,
  jungle/relic trackers, scoreboard probe), verified by grep for `augment_capture::` /
  `capture::` in `jungle_tracker.rs`, `relic_tracker.rs`, `scoreboard_probe.rs`.
- `augment_catalog.rs` + `augment_picks.rs` — `entries(locale)` → `entries()` (#29).
  Proof: the only production caller passed `None` (`augment_picks.rs`); `folder(None)`
  is now computed inside `entries`. Repo grep for `augment_catalog::entries` shows no
  other caller (backend integration tests included).
- `augment_overlay.rs` — removed `_variant` from `TierIndex::from_envelopes` (#49).
  Proof: `#[cfg(test)]` helper; all 14 call sites are in the same file's tests and
  updated (including the multi-line `tiers()` helper and the variant-loop test, which
  still sets `active.key.mode_variant` separately).
- `augment_overlay.rs` — removed `Active::tier_supported` field, its `begin()` writes
  and the `schedule_tier_refresh` gate (#50). Proof of always-true: `begin()` returns
  `Err` unless `Mode::from_queue(queue_id, gameMode) == Some(mode)` (Arena queues
  1700/1710/1740, Mayhem 2400/3270) before `Active` is constructed, and
  `begin_session` re-validates the same pairing; the removed `matches!` was therefore
  true for every constructed `Active`. Test helper `active()` updated.
- `Mode::name()` (#57) — new `pub fn name(self)` in `augment_selection.rs`; replaced
  the `if mode == Arena { "arena" } else { "mayhem" }` blocks in `TierIndex::scope`,
  `begin`, `load_tiers`, and two test sites in `augment_overlay.rs`. Identical strings.
- `publish()` / `stop_and_publish()` (#73, #78) — the six
  `publish_sync(EVENT, snapshot)` sites in `augment_overlay.rs` now call `publish`;
  `on_game_end` and `set_augment_overlay_enabled` share `stop_and_publish`
  (store-then-stop order in `set_augment_overlay_enabled` preserved).
- `read_cards` (#74) — one `last_differs: Option<bool>` computation replaces the
  `stable` and `rerolled` match blocks. Equivalence checked case by case:
  `stable == (last_differs == Some(false))`; `rerolled` is `Some(changed)` for
  both-present, `false` for both-missing, `true` for mixed — exactly the old arms.
- Renamed test `fewer_than_three_card_rects_hide_on_the_first_tick` →
  `slots_complete_requires_exactly_three_rects` (#82); body only asserts
  `slots_complete`. No other reference to the old name in code (one historical
  research-ticket doc mentions it; left untouched).
- `augment_picks.rs` — added test `mayhem_eog_reads_camel_case_slots_without_uppercase_keys`
  (#87) isolating the `playerAugment{n}` fallback in `stat_ids` (existing Mayhem test
  only had the camelCase key duplicating the uppercase value).
- `augment_provider.rs` — removed `_variant` from private `Context::new` (#98);
  callers `general_tiers`, `champion_tiers` (parameter kept at the pub boundary,
  renamed `_mode_variant`), `normalize_sample`, and test helper `context()` updated.
  The variant loop in `source_cache_is_bound_to_mode_and_champion_without_invented_variants`
  became vacuous (asserted a construction equals itself) and was removed; test renamed
  to `source_cache_is_bound_to_mode_and_champion`, remaining assertions unchanged.
- `augment_provider.rs` — envelope tier handling (#117): `tier_id` computed once per
  row, label via new `tier_label(id)`; both champion and general branches updated;
  orphaned `tier()` helper deleted (grep: no remaining callers). For every input
  `tier_id` returns `Some(1..=5)` or `None`, and `tier_label` maps 1..5 to S/A/B/C/D
  exactly as the old `tier()` + `zip(tier_id(...))` did.
- `augment_provider.rs` — diagnostics insert (#127): `diagnostic.clone()` with a new
  `Clone` derive on `FetchDiagnostic`, replacing the field-by-field copy; the same
  diagnostic value is still used for the changed-log lines.
- `augment_provider.rs` — `fingerprint(html)` parameter renamed to `serialized` (#130).
  The `html-fnv1a64-` output prefix is a `dataVersion` contract and was not changed.
- `now_secs` (#56) — production `SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()`
  in `augment_overlay::rate`, `augment_provider::CacheInner::get`, `augment_provider::fetch`,
  and `augment_selection::apply_rating` replaced by `crate::recommendations::now_secs()`
  (defined as `duration_since(UNIX_EPOCH).map(as_secs).unwrap_or(0)` — identical,
  since `Duration::default()` is 0). Test sites keep `.unwrap()` (see #63 RULE) and
  now import `SystemTime`/`UNIX_EPOCH` inside their `tests` modules; the top-level
  imports in provider/overlay were narrowed to avoid unused-import warnings.
- `augment_selection.rs` — `queue_matches(mode, queue_id)` (#156) is now the single
  full queue table, used by `Mode::from_queue` (same gameMode pairing), `begin_session`,
  and the `apply_rating` base-population check. The legacy subset
  `(Arena, 1700|1710) | (Mayhem, 2400)` in `context_allowed` is intentionally narrower
  and was kept.
- `augment_selection.rs` — `TIER_SCALE` const (#169) used in `apply_rating` and in
  `TierIndex::scope` rating construction (`augment_overlay.rs`).
- `augment_selection.rs` — 172800 literals (#131) in `apply_rating` and
  `TierIndex::scope` now use `crate::augment_provider::SOURCE_MAX_AGE` (48*3600).
- `augment_selection.rs` — `advance_generation()` (#173) shared by `begin_session` /
  `finish_session` (generation increment, sequence and last-observation reset).
- `augment_selection.rs` — `watchdog` made private and `EVIDENCE_TTL_MS` narrowed to
  `pub(crate)` (#180). Proof: repo grep for `.watchdog(` outside this file finds no
  caller; `EVIDENCE_TTL_MS` outside this file occurs only as independent constants in
  `native_overlay_bridge.rs` (never-touch) and overlay `gate.rs`.
- `augment_selection.rs` — renamed test `hidden_without_offer_and_invalid_geometry_close`
  → `invalid_card_geometry_without_offer_closes` (#176); body constructs only an
  invalid-geometry `Visible` observation, never `Evidence::Hidden`.

## Deleted tests

None deleted outright. Two test bodies were edited as part of the changes above:
the vacuous variant loop in provider `source_cache_is_bound_to_mode_and_champion`
(the loop asserted `Context::new(..., variant)` equals itself for every variant;
the parameter it exercised never influenced the value, and the remaining assertions
— mode binding, invalid mode/slug rejection, URL — are unchanged), and the two test
renames (#82, #176) which change no assertion. No test was skipped or weakened
beyond the removed tautological loop.

## Cross

- #3 `Capture::start` deletion: delete `Capture::start` in `augment_capture.rs`;
  switch `jungle_tracker.rs:546`, `relic_tracker.rs:682`, and
  `augment_overlay.rs` `Vision::start` to
  `Capture::start_with(&mut CaptureDevice::default(), window, geometry, true)`.
  Note the error diagnostics in `start_inner` will then use the caller-supplied
  geometry instead of a recomputed one.
- #12 Epilogue helper: add `pub fn locate()` (find_game + geometry) to
  `augment_capture.rs` and adopt it in the `jungle_tracker.rs` / `relic_tracker.rs`
  loops (not owned).
- #19 `borderless` parameter: remove it from `Capture::start`/`start_with`/`start_inner`
  in `augment_capture.rs` (hardcode the current `true` behavior) and drop the argument
  at `jungle_tracker.rs:546,1488`, `relic_tracker.rs:682`, `scoreboard_probe.rs:561`.
- #79 Forwarder: delete `get_augment_selection_snapshot` in `augment_overlay.rs`;
  in `inproc.rs:560` replace it with
  `serde_json::to_value(overlay.snapshot_typed()).unwrap_or(Value::Null)`
  (the private `snapshot()` helper in the overlay impl does exactly this wrapping;
  `snapshot_typed()` is the existing pub entry point).
- #99 `mode_variant` plumbing: drop the parameter from `champion_tiers` and
  `fetch_champion_augment_tiers` in `augment_provider.rs` and stop passing the IPC
  payload field at `inproc.rs:378`; the wire field itself stays.
- #103 Tier label/rank copies: provider now maps once via `tier_label`; remaining
  numeric→label copies in `recommendations/tier_list.rs` (~line 168) and
  `augment_tiers.rs` (svg tier mapping), plus the two core `TIERS` constants in
  `companion-core/src/champs_model.rs` and `overlay/augments.rs`, need central edits.
- #111 Wrapper: delete `fetch_champion_augment_tiers` in `augment_provider.rs`;
  call `champion_tiers(backend, champion_id, &mode, mode_variant.as_deref())` at
  `inproc.rs:378` (not owned).
- #172 Max dimension: define one constant (e.g. in `augment_selection.rs`) and use it
  in `augment_selection::Geometry::valid` and `augment_vision::analysis_crop`
  (not owned); `native_overlay_bridge.rs` copy is never-touch and handled centrally.

## Bugs

- #47 `augment_catalog::entries()` downloads via reqwest `.json()` with no
  content-length or chunk cap, unlike `mode_entries` in the same file (4,000,000-byte
  cap with incremental check). Trigger: the CommunityDragon endpoint (or a redirect
  target signer) returns an arbitrarily large body; the whole body is buffered in
  memory before parsing instead of being rejected as oversized. Fix is a behavior
  change (reject large bodies), so not applied under rule 4.

## Checks for the orchestrator

- `cargo fmt --all -- --check` in both workspaces, then
  `cargo clippy --all-targets --all-features -- -D warnings` and `cargo test` in both
  workspaces (or `scripts/gates.sh rust`). Particular compile risks to confirm:
  `queue_matches` pattern syntax, `Mode::name()` call sites, `TIER_SCALE` visibility
  from `augment_overlay.rs`, `SOURCE_MAX_AGE` range types, `FetchDiagnostic: Clone`,
  private `watchdog` called from the same-file `tests` module, and the narrowed
  `std::time` imports (provider/overlay now import `SystemTime`/`UNIX_EPOCH` only
  inside `#[cfg(test)]` modules).
- Renamed tests: `slots_complete_requires_exactly_three_rects` (overlay),
  `invalid_card_geometry_without_offer_closes` (selection),
  `source_cache_is_bound_to_mode_and_champion` (provider) — update any external
  test-name registries if they exist.
- Snapshot/SSR gates that touch augment payloads: `npm run verify` is not required
  for this backend-only change per repo rules, but the overlay badge tests
  (`panel_augment_badges`) exercise Snapshot JSON and should be run via the Rust gates.
- `git diff` line endings: `augment_overlay.rs` was rewritten with CRLF by the
  editor tooling; git reports it will normalize to LF (autocrlf), numstat is
  reasonable (52+/78−), but please confirm the diff shows only the intended hunks.
