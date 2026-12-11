## Findings

**BLOCKER: `crates/companion-backend/src/recommendations/normalize.rs:167-186`. The "numeric population" fix breaks section fill across providers.**
This came in with `fix(backend)` 4f89e72.
- Old: `"population": value["metadata"]["population"].as_str().unwrap_or(if queue == "SR" { "ranked-solo" } else { queue })`
- New: `Value::Number(n) => n.to_string()`

What breaks:
- `context.population` is the population *type*, and two checks compare it:
  - `same_population` (normalize.rs:339-353) is used for SR donors.
  - `donor_compatible` (resolver.rs:63-81) says "Only the rank is relaxed. The population type must match."
- Three providers write a sample count into `metadata.population`:
  - Deeplol: `"population": lanes_sum` (deeplol.rs:257)
  - Lolalytics: `"population": population, "populationKind": kind` (lolalytics_direct.rs:403). Its separate `populationKind` is exactly the label the old fallback produced.
  - Mobalytics: `"population": population` (mobalytics_direct.rs:233)
- Op.gg sets no population (opgg.rs:97), so it stays `"ranked-solo"` / `"ARENA"`.

Before, all of these were `"ranked-solo"` (SR) or the queue label (modes). Now each Deeplol, Lolalytics and Mobalytics candidate gets a unique number. `donor_compatible` and `same_population` therefore fail between them and op.gg/Blitz, and between each other. `choose_candidate` (resolver.rs:192-197) stops borrowing missing sections. This also hits the documented D-60 case in the `donor_compatible` doc comment: a Lolalytics ARENA base filled from the all-rank op.gg donor.

The resolver tests did not catch it because they hand-write `"population":"ARENA"` / `"ranked-solo"` on both sides and never go through `source_context`.

Smallest fix: revert the `source_context` hunk and delete `source_context_keeps_a_numeric_population`. If the count should be shown, carry it in a separate field, not in the identity field.

**MINOR: `crates/companion-backend/src/inproc.rs:816` (`storage_init_verdict_distinguishes_pending_ready_and_failed`). The test does not guard the fix it was added for.**
- The defect was that the 60 s wait loop never rechecked after its last sleep. The new recheck is in `storage_initialize`'s loop (inproc.rs ~656-668).
- The test only exercises `init_verdict`. Deleting the post-loop recheck would still pass it.
- Fix: test the wait function with a storage that becomes ready during the last sleep, or accept it as is.

**MINOR: `crates/companion-backend/tests/catalog_args.rs:14`. Deleted tests covered live binding behaviour that the remaining test does not pin.**
These cases are no longer pinned:
- `withStatus` / `allowFallback` given as `null` or omitted bind as `None`, and `json!(null)` args are accepted.
- `{withStatus:1, allowFallback:"no"}` reports `withStatus` first, i.e. the order of the two flags.
- A `withStatus` given as a map is refused.

The remaining in-process test only checks single-field errors and locale before withStatus. `contract.rs` covers empty args and optional names, but not null values or this ordering. Fix: add those 2–3 cases to the remaining `invoke` table.

**MINOR: `crates/companion-backend/src/recommendations/resolver.rs:139`. Dropping the legacy cache key `auto:v3:ddg` is a behaviour change (benign).**
- Old `current_patch` returned a persisted `auto:v3:ddg` patch while it was within its TTL.
- Nothing writes that key any more, so the only effect is for a RecCache persisted by an older build within one TTL window: the app now fetches the version list instead. Acceptable, but it is not on the decided list.

**MINOR: `crates/companion-backend/src/lolalytics_direct.rs:49`. `CONTEXT_FIELDS` dropped `"champion"` and `"page"`.**
- Nothing reads those keys, but `Graph::fields` calls `self.reference(..)?` for each listed key.
- Removing them means a bad reference in those two fields no longer fails the page, and the MAX_NODES budget is spent differently.
- This only makes failure paths looser. Note it, or restore the two keys if strict parsing was intended.

**MINOR (comment, outside my paths): `crates/companion-ipc/src/payloads.rs:83`.** It still says "Mirrors `storage.rs::StorageChange`", but that struct is gone; storage now builds `AppStorageChangedPayload` directly.

## Checked and fine
- **Game-boundary files.** Only visibility, comments and dead code changed: `lcu_client.rs`, `hold_keys.rs`, `win_overlay.rs`, companion-win `lib.rs`.
  - `game_config.rs` only lost the unused Width/Height parsing and `Serialize`/`Deserialize`. `scale_milli` is byte-identical to the two old copies; `set_borderless_windowed`, `set_borderless_at`, `restore_at` and the backup path are untouched.
  - In `live_client.rs`, the removed `context["championId"]` and `context["role"]` writes are read by no consumer: jungle, scoreboard, relic, augment and native bridge were grepped. The `live` event still carries `championId` and `role`.
- **LCU write path.** `game_watcher.rs` has no hunks in `HttpLcuWriteApi`, `lcu_post`/`lcu_delete`/`lcu_patch`, `import_runes_with` or `import_spells_with`. `cloned_lcu` keeps the "LCU nicht verbunden" error text. `tests/lcu_write_guard.rs` is unchanged.
- **Moved tests.**
  - The 13 profile tests and the `game` fixture moved from `game_watcher` to `profile_parser` byte-identical (diffed).
  - `emit_status` test moved host→game_watcher unchanged.
  - Rewritten tests:
    - The replay test is now stronger: it previously compared LoadingScreen to its own payload.
    - Helpers were extracted (static_data, match_history, storage, relic) with identical fixtures.
    - Deleted relic tests only covered the removed `fresh` flag and the `apply_config(Err)` path.
- **`profile_parser`.** Copy merges are identical:
  - `ordered_own_games`: own participant first, then gameId dedup.
  - `insert_kda_cs_gold` keeps the same key order.
  - `item_ids`, `spell_ids`, `legacy_*`, `stat_shards`.
  - Fixes: the mastery `take(5)` now runs after the filter, and match detail gains `profileIconId > 0`, which the DB path already emits (match_history.rs:719-724).
- **Trends (decided change).** The guard runs before any fetch, and the error text is new only for `None`. `trends_tier` via `RANK_OPTIONS` has the same 8 values with an Emerald default. `cache_get_stale_marked` behaves like the inline marking. The cache key format is unchanged.
- **Blitz.** Shared `BOOTS_IDS` minus the unproven ids gives the old 9 ids plus 3005, 3008 and 3175. `rate_value` equals the old `f`. `OPGG_POSITIONS` is the same literal. The CSV late-items fix is correct.
- **Mobalytics.** The arena augments block was dead, because `BUILD_FIELDS` never requested `augmentOptions`. Passing the whole `champion` object is equivalent: only `id`, `build` and `stats` are read, and the id is checked first. `sr_tier_entry` already sets `championId`.
- **Native bridge (decided change).** It starts only on the exact value `"1"`, and only the server thread is gated.
- **Host (decided change).** `probe_loading_target` and `primary_monitor` move to the host. The desktop host matches the old `NoShellWindow` probe and shell→native monitor fallback. The handover reads windows in the same order, so window messages are unchanged.
- **`scoreboard_probe`.**
  - The missing-HUD fix only removes the per-poll reset when the key and scale are unchanged: capture already needs a key, and the Some→None transition still resets once.
  - `itemdiff_v1` now goes through `read_switch(.., true)`, the same call `companion-overlay/src/gate.rs:408` uses.
  - `finish()` restructure is equivalent.
- **`loadscreen_manager`.** `loading_phase == Prepare` is exactly `"ChampSelect"`. The roster sort is still stable. `own_participant` is equivalent to the inline lookup, `from_pref().enabled` equals `v["enabled"] == true`, and the `prevTier` fix filters NONE and UNRANKED.
- **`storage.rs`.** `MIGRATIONS` and the inhibitor SQL are byte-identical (diffed). The `SECRET_STORAGE_KEYS` values are unchanged. `AppStorageChangedPayload` serializes like the old `StorageChange`, including `value: null`. `UPSERT_SQL` has the same semantics.
- **`jungle_tracker`.**
  - Lock scope: the double-checked `initialized` flag is safe against `set_jungle_tracker_config`.
  - Logic is equivalent:
    - `rift_header` and `hud_geometry` match `prepare_live`.
    - `prepare_calibration`'s changed error texts are discarded (`.ok()`).
    - `current_without_lock` and `reset_pipeline` are equivalent; extra `frame_at = None` is unobservable.
    - `JunglerFacts::from` and the `is_camp` region change match (12 camps = 12 jungle-region locations).
    - Moving `our_side` into `update` is equivalent, since only `emission` reads it.
- **`shell_commands`.** Lock, save and store order is unchanged. The Relaxed→Acquire change only makes the ordering stronger.
- **Recommendations.**
  - Removed arms and guards are unreachable:
    - Op.gg Mayhem URL (Mayhem routes to `opgg_mayhem_page`).
    - The selected-twice guard in `distinct_item_builds` (overlap ≥ 1.0 already skips it).
    - The Deeplol favored/counters `retain`, which was a no-op.
    - The Deeplol ARAM early return (Deeplol is SR-only).
    - The `describe_sections` trends branch (already in `section_present`).
    - The probuilds `champion_id == 0` wildcard (the app only sends real ids).
  - `top_by_win_rate` uses the same stable sort and top 8. `failure_key`, `syn_key`, `syn_data_key` and `matchups_key` produce the same strings. The `http-error` cooldown fix is correct.
- **Other modules.** Equivalent helpers in:
  - `static_data`: TTL and backoff constants equal; `retry_at`, `load_failure`, `answer_of` equivalent.
  - `image_cache`: hex and digest equivalent; the write-failure fix is a real defect fix.
  - `riot_api`: routing tables, `count_for` and the key reads are equivalent.
  - `relic_tracker`: the removed `View::start` client check is already enforced by `capture_compatible`.
  - `augment_overlay` / `augment_provider`: `tier_supported` was always true after `begin`'s queue check. `snapshot()` equals `to_value(snapshot_typed())`, and `Capture::start_with` is always borderless.
  - CDragon URLs were checked character by character.
  - Events: `to_raw_value` produces the same bytes.
- **`test-support` feature.** It is only enabled through the backend's own dev-dependency (resolver 2 in both workspaces), so it is off in normal and release builds.

Not verified: runtime behaviour, since I ran nothing by instruction. App-side callers of `fetch_champion_trends` without `championId` are outside my part.

## Verdict
CHANGES_REQUIRED. Required change: revert the numeric-population hunk in `source_context` (normalize.rs:167-186) and its test, or move the count to a separate field so `context.population` stays the population-type label used by `same_population` and `donor_compatible`.