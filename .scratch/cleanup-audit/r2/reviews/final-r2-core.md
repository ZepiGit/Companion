## Findings

**MAJOR: the JADE fix also changes network requests, and nothing tests that part.** `crates/companion-core/src/draft_board/session.rs:1145-1148` and `:1271`, commit 5472ebf

- **Old code:** `settle_meta` read the slug from the plain table: `.champs.as_ref().and_then(|champs| champs.get(&champion))`. For a 60000+ (JADE) champion id that lookup misses, so the function hit `else { return out; }` and sent no request. `settle_recommendation` sent `"slug": ""` with its Synergies request.
- **New code:** both places use `.champ_by_id(champion)`.
- **What changes:** in a JADE match, `settle_meta` now sends `Request::Recommendations` with `"championId": 60015, "slug": "Sivir"`, and the Synergies request carries the base slug. Before, no recommendation fetch happened at all.
- **Why it matters:** the commit only claims "a JADE id keeps its name and icon". Its test (`banner.rs:416 a_jade_id_resolves_to_its_base_champion_name`) only checks `catalog_name`. Nothing covers the new fetch or how providers and `recommendation_matches` handle id 60015. A failed fetch would now show up as `LiveSignal::Unavailable` plus a log line, where before nothing happened.
- I could not check what the old JS did here; the `ui/*.js` sources are no longer in the repo.
- **Smallest fix:** keep the plain-table lookup at these two request sites (the fix then stays limited to names and icons). Or keep the new behaviour, add a test that pins the request and document it as a decided change.
- **Also:** the doc comment at `banner.rs:76` still says `LolData.champs?.[id]?.name`, but the body now uses `champById`. `crates/companion-app/src/builds/probuilds_card.rs:510` keeps the plain lookup on purpose, so the codebase now has both behaviours.

**MINOR: a stored minimap anchor saved as an array is now accepted.** `crates/companion-core/src/overlay/minimap_layer.rs:77-79`, commit 0ac64f4

- **Old code:** `let (x, y) = (number(value.get("x"))?, number(value.get("y"))?);` only accepts an object with numeric `x` and `y`.
- **New code:** `super::unit_point(value)`, which is `serde_json::from_value::<Point>(…)`. The serde-derived struct also reads a sequence, so `[0.5, 0.5]` becomes a valid anchor.
- **Effect:** `anchors_of` (user calibration frame) now accepts array anchors. `calibration_of` (line ~252, still `p.get("x")`) rejects them, so the two readings of the same `minimapCalibration_v1` entry now disagree. This only happens with hand-edited or corrupt storage.
- **Fix:** restore the old body here, or start `overlay::unit_point` with `value.as_object()?`.

**MINOR: the versus-label fix changes more than the label, and its test does not cover the label.** `crates/companion-core/src/draft_board/banner.rs:89`

- **Wider than claimed:** `"MID" | "MIDDLE"` was added to the shared `role_label`. The chips use it too (`:110`). So the own chip's role in a solo-lane live match without a named opponent now reads "Mid" instead of "MIDDLE". The commit only claims the versus label.
- **Weak test:** `every_lane_role_has_a_translation_not_a_raw_key` only calls `role_label`. If the versus path in `banner_matchup` went back to `t(&format!("pos.{}", role.to_lowercase()))`, the test would still pass.
- **Fix:** either note the chip change as intended, or add a `banner_matchup` assertion on `vs` for `UTILITY`/`BOTTOM`.

**Note (not a defect):** the decided change claims "one `js_round` replaces all copies and the `f64::round` ports". About 15 `.round()` calls remain in core:
- `live_board/next_buy.rs:205,237`
- `overlay_cards/preview.rs:541`
- `overlay_cards/jungle.rs:360`
- `profile.rs:124,463,473`
- `profile_history/row.rs:311,317`
- `rec_model/js.rs:37`
- `trends/chart.rs:205`

All the ones I checked work on values that cannot be negative, so their output is the same as `Math.round`. No change is needed; the claim is just broader than the code.

## Checked and fine
- **`js_value::js_round`:** the tie rule is the old floor comparison and zero always comes out as +0. All 13 removed copies and their call sites were checked. Only `jungler`, `panels`, `augments::round2` and `shell::autoscale_zoom` used `f64::round`, which is the decided change. `whole` and `rounded_text` keep their zero check. `pet` legs give the same result for negative halves.
- **Merged helpers are identical to every former copy:**
  - `finite`, `json_num`, `json_map`, `utf16_len`
  - `JsNumber`, including -0 and non-finite values
  - `js_min`, `js_max`, `js_min_all`, `map_matches`, `strict_equals`
  - `clock_text` (replacing `format_clock` and `format_label`; their inputs are always ≥ 0)
  - `grouped_number` (replacing `locale_int`)
  - `ChampionTable::from_meta().slugs()` (replacing `champion_slugs`)
  - `replace_tokens` (sequential replace-all, same as the old settings loop)
  - `source_text` (head version merged into the panel version)
  - `favorite_build`/`favorite_index`, `js_text` (replacing `text_of`), `games_text`, `stat_tag(…, ignore_win_rate)`, `without_win_rate`
  - `progress_counts`, `take_one`, `open_build_entries`
  - `is_safe_integer` (`revision < 0` is still rejected)
  - `safe_revision`, `BuildHotkeys::normalized`
- **`jungle_route` typed projection:** `points_typed` gives the same result as the old JSON round trip. The origin is already filtered by `Origin::valid`, non-finite geometry ends in `None`, and anchors use the same three-way rule. `admit` matches the old `admit_live`, including the key order of the golden dispatcher output.
- **`relics`:** the dedupe still drops every row of a duplicate id, and the map-12 gate is unchanged.
- **`live_board/board.rs`:** the two `render_matchups` calls removed from `language_changed` were no-ops, because of the signature gate and because `set_runtime` is idempotent. `TickStamp` is unchanged (`CARDS` equals the old `TICK_CARDS`), and `back_to_build_order` writes in the same order.
- **`dashboard`:** the single `read_json` in `apply_runtime` is equivalent, since cards are a subset of `LAYOUT_DEFAULT` and a corrupt value is still removed exactly once.
- **`draft_board/session.rs`:**
  - the precomputed opponents and rates in `render_pick_card` are only used when `own`, where they are identical to the recomputed ones;
  - `end_match` keeps the order of effects;
  - `refresh_banner` reuses its resolved champion, and `resolve_champion` reads no banner fields;
  - `apply_lang` now bumps `matchup_renders` once instead of twice, but the topbar's Remount epoch still changes either way;
  - `compatible_recommendation_in` derives `arena` from `ItemMode` correctly.
- **`builds_model`:** the U+FEFF/U+0085 trim fix is real and its test fails on the old `str::trim`. `upsert_build` and `remap_off` are equivalent.
- **`meta_chain`, `item_status`, `catalog_loads`, `prefs`, `rec_model/**`:**
  - `ask.start()` mapping and `failed_until_ms` are unchanged, and the lock is still 60 000 ms;
  - the dropped consumable filter in `adopt` is already covered by `availability` for `Purpose::Recommendation`;
  - the `ImportPlan.incomplete` flag matches the old check on the log string;
  - `Visibility` index 7 is "matchups";
  - `SHARD_ROWS` is identical;
  - the trends tier and role tables equal `RANK_OPTIONS` and `canonical_role`.
- **`overlay_cards`:**
  - `hold_key` can never be empty, because `hold_config_for` defaults to Tab;
  - the new loadscreen `enabled.is_some() || busy` condition is equivalent to the removed `hydrated` and `request` flags;
  - the hydration `connecting` flag equals `wanted || in_flight`;
  - the fullscreen preflight keys contain no `{n}`;
  - illustration legend keys and their order match character by character;
  - `HoldDoc` is never mutated.
- **`pet`:** neighbour order and checks in A* and `largest_region` are unchanged, and `query_pairs` matches the old `pet_off` and `hour_override`.
- **`profile*`:** `row_view` reuse in `pool_detail` gives the same output, and `perf_chart` axes equal `perf_axes`.
- **IPC:**
  - `PIPE_PREFIX` builds the exact same pipe and log names;
  - `lock_recover` is the same `unwrap_or_else(PoisonError::into_inner)`, with the same lock scopes;
  - `Relaxed` atomics are unchanged;
  - `poll_fn` is equivalent to the removed `NextEvent`/`NextWindow`, and `terminal_poll` is identical;
  - `Queued` → `Ordered` has the same variants, and the removed `from_receiver` and `SetJungleTrackerConfigArgs` had no callers;
  - wire names, payload shapes and storage key literals are unchanged.
- **i18n:** none of the 47 deleted keys is referenced literally or built dynamically:
  - `draft.trinket.` is only built with `sweeper` or `yellow`;
  - `jungle.status.` only with the 8 validated statuses (none is `loading` or `stale`);
  - nothing builds `pet.bond.` or `loadingView.` keys;
  - eval scripts, tools and tests were checked too.

  The only golden change is `keyCount` 1042 → 995.
- **Tests:**
  - every removed assertion was redundant: the zero-count support case, `explicit_nulls` back-serialization (strict `roundtrip`/`assert_json_close`), the `CARDS`/`HOLD_ROWS` counts (still pinned against the golden), and a tautological `profile.rs` assert;
  - fixture-only tests were removed;
  - derived fixtures were diffed with `jq` against the deleted files and are identical;
  - case-count guards were tightened to `==`;
  - the `start_paused` invoke test still asserts the full timeout.

**Could not verify:** behaviour against the original JS (the `ui/` sources are gone). Per the assignment I ran no builds or tests.

## Verdict
CHANGES_REQUIRED. Required change: either limit the JADE `champ_by_id` switch to names and icons (revert `session.rs:1147` and `:1271`), or keep it as a deliberate change with a test that pins the new request. The MINOR items are optional.