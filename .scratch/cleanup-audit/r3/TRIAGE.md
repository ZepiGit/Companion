# R3 triage: consolidated audit findings

Source: 48 findings files in /root/r3/findings (24 shards x reviewers A and B: APP1-4, BE1-5, CORE1-5, IPCWIN, OV1-2, PW, TAPPBE, TCORE1-2, TOV1-2, TOOLING), 565 findings in total. All 565 ids appear below. Where several findings describe the same thing they are merged into one entry that lists every id.

## Summary

| Bucket | Merged entries | Meaning |
|---|---|---|
| 1 do now | 141 | delete/simplify (and test-only optimize, dead dependencies) with no behaviour change, no seam/golden/snapshot/boundary touch, confidence >= 75 % |
| 2 do with care | 99 | product optimize / weak-assumption bug fixes with evidence, or bucket-1 kind at 60-74 % or with a reviewer contradiction; each names what a test must show |
| 3 owner questions | 61 questions (bundles of related findings) | visible behaviour, seam, goldens, frozen snapshots, boundary files, or reversing an R1/R2 decision; German question for Michel |
| 4 skip | 68 | low value, low confidence, unmeasured performance, or reviewers contradict |

- Estimated lines saved: bucket 1 about 4,200, bucket 2 about 2,750, together about 6,900 (reviewer estimates, net of added test lines; mostly test and test-only code). Bucket 3 would add up to about 6,000 more if Michel says yes (largest: Q-ALOCALE 2,380, Q-RIOT 900, Q-BRIDGE up to 900, Q-OVCATALOG 700, Q-FONTS 630).
- 45 implementation units (U01-U45) for buckets 1 and 2, grouped by area.
- Urgent: **Q-SEASON** (BE2-A-01 + B-01). Season labels are hard-coded 2026/2025 and go wrong at the next season start, in about four weeks.
- Bug fixes with clear evidence (bucket 2): IPCWIN-A-01 (a null HUD field loses all in-game state), CORE4-B-08 (season stripe dropped during profile load), BE1-B-04 (one failed POST cools down all Mobalytics POSTs), BE5-A-09 (Riot backfill errors reported as "up to date"), CORE1-A-07 (one bad overlayHold entry voids all holds), OV2-A-04 (failed icons never retried), OV1-A-06 (catalog backoff on the wall clock), APP4-A-05 (desktop errors never reach the log files), TOOLING-B-10 (CI skips pushes whose Markdown is a test input).
- Strongest agreement (three or more findings, two or more shards): live payload parsed 3-4x per tick (six findings, U07); web-time unused (five, U43); R2 jungle constants never adopted (four, U19); duplicated overlay test helpers (five, U37); one test binary per crate (four, U39); region-or-default copies (four, U25).
- Contradictions, each moved down a bucket: CORE3-A-01 vs TCORE1-A-01 on deleting to_json (kept); TCORE2-A-09 gate vs CORE5-A-04 delete of prefs KEYS (gate B1, delete B2); TCORE2-A-04 vs the R2 rule cited in CORE5-B-04 (B3 Q-PET64); APP4-A-08 vs B-14 on deleting tr (B4); TCORE2-A-02 vs B-10 (B2); BE3-A-18 vs B-01 on the Arena branch (B3); APP1-A-07 vs B-01 on the worth of the LiveHost fix (B4).

## Rules applied
- Boundary files (lcu_client.rs, live_client.rs, hold_keys.rs, game_config.rs, win_overlay.rs), their test modules included: always bucket 3. Small cleanups there are bundled into one question per file.
- Goldens: reading a golden in a faster way (caching) is bucket 1. Changing a golden file, its expected counts, or the code only a golden runs: bucket 3. Changing harness code so it feeds typed values: bucket 3 (Q-GOLDHARNESS).
- Frozen snapshots: any added, removed or changed PNG is bucket 3. A change that must leave all PNGs byte-identical stays in bucket 1/2, with "snapshots must stay" noted.
- Tests are deleted in bucket 1/2 only where the finding names the test that pins the same assertion. Where the pin is only indirect: bucket 4.
- Product performance work: bucket 2 only with merged confidence >= 75 % and low risk, otherwise bucket 4.
- Linux: Michel said Linux is not important, so Linux-only cleanups are not raised in confidence. The Linux CI job itself is Q-LINUXCI.
- Path shorthands: app = crates/companion-app/src, core = crates/companion-core/src, be = crates/companion-backend/src, ov = crates/companion-overlay/src, ipc = crates/companion-ipc/src, win = crates/companion-win/src. Paths under tests/ are relative to that crate. "~N L" = estimated lines saved.

## Suggested order
1. U43-U45 (manifests, scripts, CI) and the pure-test units U27, U28, U30, U36-U38: smallest risk, quick wins.
2. Crate-local bucket 1 units: U01, U03-U06, U09-U12, U14-U17, U21-U23, U25-U26, U29, U32, U34-U35, U40-U41.
3. Bucket 2 work: U02, U07, U08, U13, U18-U20, U24, U31, U33, U39, U42. Write the named test first.
4. Bucket 3 only after Michel answers. Q-SEASON first.

## Bucket 1 and 2: implementation units

Each unit can be done and reviewed in one go. Inside a unit the order is delete, then simplify, then optimize. `[B1]` = do now, `[B2]` = do with care (the "Test:" note says what a test must show). Entry format: ids | title | category | files | lines saved | behaviour | seam/golden/snapshot/boundary | risk | merged confidence.

### companion-app

#### U01 app profile: dead code and helpers
- [B1] APP1-A-03 | 4 dead CSS rules (.profile-layout etc.) | DELETE | app assets/profile.css | ~15 L | none | n | low | 85
- [B1] APP1-A-04 | duplicate test helpers history/ssr_tests vs test_support | SIMPLIFY | app profile/history/ssr_tests.rs, profile/test_support.rs | ~30 L | none | n | low | 85
- [B1] APP1-A-05 | accounts.rs icon pair + peek-catalog twins | SIMPLIFY | app profile/accounts.rs, profile/mod.rs | ~8 L | none | n | low | 80
- [B2] APP1-A-06 | TimelineBegin enum -> Option<u64> | SIMPLIFY | app profile/history/state.rs, ssr_tests.rs | ~10 L | none | n | low | 70. Test: existing timeline SSR tests unchanged.

#### U02 app profile: performance and data-loss fix
- [B2] CORE4-B-08 | first snapshot write of own-profile load drops the season stripe (data-loss window) | WEAK (bug) | app profile/state.rs | ~8 L | visible: season rows kept until replaced | n | low | 75. Test: snapshot written during load still holds seasonRanks.
- [B2] APP1-B-08 + CORE4-B-07 | own-profile snapshot deep-copied 4x and written twice per load | OPTIMIZE | app profile/state.rs, core accounts.rs | ~0 L | none | storage value (bytes must stay identical) | low-med | 80+65. Test: stored JSON byte-identical before/after.
- [B2] APP1-B-02 | rail + match detail subscribe whole tab state for one chip | OPTIMIZE | app profile/mod.rs, router.rs | ~0 L | none | n | low | 85. Test: chip still updates on tab change.
- [B2] APP1-B-05 | overview clones/parses 100-match window 3x per render | SIMPLIFY | app profile/mod.rs, recap.rs | ~0 L | none | n | low | 85. Test: profile SSR output unchanged.

#### U03 app champs
- [B1] APP2-A-07 + B-09 | preview-only img_json lives in ungated module -> web_hooks.rs | DELETE | app champs/detail/items.rs, web_hooks.rs | ~15 L | none | n | low | 90+90
- [B2] APP2-A-01 + B-01 | champs/escape.rs keeps its own bridge frame; R2 move to use_bridge never landed | DELETE | app champs/escape.rs, tests/champs_events.rs | ~80 L | none | n | low-med | 85+85. Test: Escape still closes detail (Playwright champs spec); test filter in champs_events.rs re-pointed, not dropped.
- [B1] APP2-A-03 | two hand-written lang-changed effects duplicate use_language_changed | SIMPLIFY | app champs/mod.rs, champs/detail/mod.rs | ~24 L | none | n | low | 85
- [B1] APP2-A-08 | forwarders item_db, DetailHandle::retry, retry_tier_list | SIMPLIFY | app champs/detail/mod.rs | ~20 L | none | n | low | 80
- [B1] APP2-B-03 | two name-by-id tables rebuilt from Assets.champs | SIMPLIFY | app champs/tier_lists.rs, quick_pick.rs | ~20 L | none | n | low | 80

#### U04 app builds
- [B1] APP2-A-06 + B-07 + B-08 | verbatim helper copies (rec_region/tier, fetch_checked, ChampSearchIcon, slug_of, fetch_probuilds) | SIMPLIFY | app builds/mod.rs, builds/probuilds_card.rs, champs/trends/mod.rs, champs/detail | ~50 L | none | n | low | 90/80/85
- [B1] APP2-A-05 + B-06 | quick pick reads Date.now via eval; use wall_clock_ms | SIMPLIFY | app builds/mod.rs, builds/search.rs | ~7 L | none | n | low | 75+70 (two reviewers)

#### U05 app data
- [B1] APP3-A-02 + B-04 | test-only second builds model in data/builds.rs (Scope, favorites, skips) | DELETE | app data/builds.rs | ~200 L | none | n | low | 85+75
- [B1] APP3-A-03 + CORE5-A-06 | app keeps its own truthy copy; use core js_value::truthy, drop unused root re-export | DELETE | app data/builds.rs, core lib.rs | ~11 L | none | n | low | 90+92
- [B1] APP3-A-07 | set_skill_order takes two Options that are always Some | SIMPLIFY | app data/builds.rs, live/draft/mod.rs | ~8 L | none | n | low | 85

#### U06 app live
- [B1] APP3-A-04 + B-03 | runtime::refresh_ui has no product caller (R2 verdict was wrong) + the test that only drives it | DELETE | app settings/overlay/runtime.rs, live/jungle_card.rs test | ~45 L | none | n | low | 90+80
- [B1] APP3-A-05 + B-02 | ov-jungler--pulse class + reduced-motion eval with no CSS reader | DELETE | app live/jungle_card.rs | ~50 L | DOM loses an unstyled class | n | low | 80+85
- [B1] APP3-B-01 | ChampionSelection.match_context mirror signal, only is_some read | DELETE | app data/champion.rs, live/draft/mod.rs | ~20 L | none | n | low | 85
- [B1] APP3-A-08 + TAPPBE-A-08 | cfg twins that only widen visibility for test-support | SIMPLIFY | app live/board/mod.rs, settings/overlay/card.rs | ~12 L | none | n | low | 70+75 (two shards found it independently)

#### U07 app live tick performance (one live parse per tick)
- [B2] APP3-A-06 + B-07 + APP4-A-03 + B-09 + CORE2-B-08 + IPCWIN-B-05 (step 1) | live payload parsed 3-4x per tick plus a deep clone | OPTIMIZE | app state.rs, settings/overlay/events.rs | ~5 L | none | n | low | 85/85/85/80/x/75 (six findings, four shards). Test: one parse per tick (counter in test-support) and identical live-tab SSR.
- [B2] APP3-B-09 + BE1-B-14 | checked! / consumers deep-clone each answer only to validate its shape | OPTIMIZE | app live/draft/mod.rs, live/board/mod.rs, champs/detail/mod.rs, trends/mod.rs | ~5 L | none | n | low | 75+80. Test: invalid answers still rejected.
- [B2] APP3-B-06 | Inputs::of deep-copies Assets each call when no item table | WEAK | app live/board/mod.rs, live/draft/mod.rs, data/static_data.rs | ~0 L | none | n | low-med | 75. Test: board output unchanged with and without item table.

#### U08 app settings
- [B1] CORE2-A-06 | ControlsView.minimap_disabled is golden-pinned in core, app recomputes it | SIMPLIFY | app settings/overlay/card.rs | ~6 L | none | n (golden unchanged) | low | 85
- [B2] CORE2-A-03 + B-07 + APP3-B-05 | OverlayModel::texts() rebuilt on every Settings render and thrown away for an empty query | OPTIMIZE | core overlay_cards/model.rs, app settings/mod.rs | ~5 L | none | n | low | 85+80+85. Test: search with query still finds; check settings-root subscriptions.

#### U09 app pet
- [B1] CORE5-A-02 + B-02 | pet "models" (Tufts, grass_after, second_offer, hour_override...) exist only for their own tests; one disagrees with shipped JS | DELETE | core pet.rs, tests/pet.rs, app pet.rs test seams | ~90 L | none | n | low | 80+85. Behaviour stays pinned by Playwright pet specs.
- [B1] CORE5-A-03 + B-04 | pet::Drawing has 5 fields nobody reads (only .mode) | SIMPLIFY | core pet.rs, app pet.rs, core tests/pet.rs | ~60 L | none | n | low | 85+75. Keep the 64-mask test (R2 RULE).
- [B2] APP4-A-04 + B-01 + CORE5-B-08 | pet 120 ms walk timer keeps messaging the shell in game / hidden window | OPTIMIZE | app pet.rs | ~3 L | none | n | low | 75+85+x. Test: timer paused while hidden/in game, resumes after.

#### U10 app shell
- [B1] APP4-A-10 + B-11 | test the_contract_event_list_has_19_entries duplicates ipc tests/names.rs::name_counts_match_the_contract_headings | DELETE | app backend_web.rs | ~7 L | none | n | low | 95+90
- [B1] APP4-A-08 (lang_of part) | i18n_ctx::lang_of forwarder | SIMPLIFY | app i18n_ctx.rs, 5 call sites | ~4 L | none | n | low | 90 (both). The `tr` deletion is contested -> bucket 4.
- [B2] APP4-A-05 + B-12 | desktop failure logs go to the invisible webview console, not the log files | WEAK (bug) | app state.rs (log_error/log_info) | ~5 L | log files gain lines | n | low | 80+70. Test: log_error on desktop reaches the log sink.
- [B2] APP4-A-09 | two page-clock helpers; sleep_ms swallows eval errors -> busy loop | SIMPLIFY/WEAK | app image.rs, pet.rs | ~8 L | edge: failing doc no longer spins | n | low | 70. Test: failing eval sleeps instead of spinning.
- [B2] APP4-A-12 | two write-failure records; PrefStore::write_errors unbounded | WEAK | app state.rs, write_queue.rs, core prefs.rs | ~5 L | none | n | low | 70. Test: error list stays bounded.
- [B2] APP4-B-03 | autoscale zoom computed twice (extra viewport eval) | SIMPLIFY | app theme.rs | ~15 L | edge: "1" vs "1.00" style string | n | low | 80. Test: zoom style string unchanged.

#### U11 app CSS
- [B1] APP4-A-01 | 53 rules in style.css always fully overridden by terminal.css | DELETE | app assets/style.css | ~141 L | none (computed styles same) | n (Playwright screenshots must stay identical) | low | 90

#### U12 app desktop host
- [B1] APP4-A-06 + B-06 | one backend held in 3 process globals | SIMPLIFY | app desktop/host.rs, main.rs | ~30 L | none | n (calls into win_overlay.rs unchanged) | low | 80+80. Windows CI build required.
- [B1] APP4-B-07 | host.rs one-to-one forwarders + closure per window event | SIMPLIFY | app desktop/host.rs | ~35 L | none | n | low | 80
- [B1] APP4-B-08 | close decision bool -> "1" -> enum, read two ways | SIMPLIFY | app desktop/chrome.rs, window.rs | ~25 L | none | n (stored key spelling unchanged) | low | 75

#### U13 app tests
- [B1] TAPPBE-B-01 | the_jungle_settings_match_the_extended_golden_in_every_language repeats two tests in the same file | DELETE | app tests/overlay_ssr.rs | ~35 L | none | n | low | 80 (pins named in finding)
- [B1] APP2-A-04 | wait_immediate in 3 copies with unbounded spin | SIMPLIFY | app champs/test_support, profile/test_support, data/static_data tests | ~20 L | test-only | n | low | 90
- [B2] TAPPBE-A-01 + B-06 | replace 5-6 hand "key exists in 4 languages" lists (~280 keys) by one catalog-wide core test | SIMPLIFY | app tests/builds_ssr.rs, champs_ssr.rs, overlay_ssr.rs; core tests/i18n.rs | ~285 L | none | n (i18n golden untouched) | low-med | 75+70. Test: new core test fails when any key lacks a language.
- [B2] TAPPBE-B-05 | overlay_ssr.rs has a second copy of the DOM parser from common/dom_lines.rs | SIMPLIFY | app tests/overlay_ssr.rs, tests/common/dom_lines.rs | ~160 L | none intended (VOID img handling unverified) | golden compare is the arbiter | low-med | 65
- [B2] TAPPBE-B-07 | live_draft_ssr compares only the zip prefix, no length check | WEAK (test) | app tests/live_draft_ssr.rs | ~0 L (+2) | none | n | low | 85. May surface a real mismatch.
- [B2] TAPPBE-A-09 + B-04 | 1.7-2.6 MB goldens re-parsed per lookup (~50x per run); cache with LazyLock | OPTIMIZE (test) | app tests/overlay_ssr.rs, overlay_chains.rs, live_draft_ssr.rs | ~0 L | none | golden read only | low | 45+75 (A doubts the gain)

### companion-backend

#### U14 backend providers
- [B1] BE1-A-06 | 3 leftovers: unused param, always-Some Option, 2 resolved-then-dropped fields | SIMPLIFY | be recommendations/lolalytics_direct.rs | ~6 L | none | n | low | 85
- [B1] BE1-B-12 | R2 leftovers: trends params always ARENA/Some; one read_bounded helper for 4 body readers | SIMPLIFY | be lolalytics_direct.rs, http.rs, blitz.rs | ~60 L | none (keep each error text) | n | low | 80
- [B2] BE1-B-13 | alias arms in pub(crate) adapters unreachable | DELETE | be lolalytics_direct.rs and siblings | ~10 L | edge: alias hits unsupported arm | n | low | 70. Test: every caller passes canonical names.
- [B2] BE1-B-04 | provider cooldown keyed by URL: one failed Mobalytics POST blocks all POSTs | WEAK (bug) | be recommendations/transport.rs, mobalytics_direct.rs | ~0 L (+5) | edge: fewer false cooldowns | n | low | 75. Test: two POST bodies, one fails, the other is not cooled.
- [B2] BE1-B-01 | op.gg/Mobalytics tier list re-downloaded per role (role in cache key) | OPTIMIZE | be recommendations/tier_list.rs | ~5 L | none (siblings share fetchedAt) | n | low | 85. Test: second role served from cache.

#### U15 backend game watcher
- [B1] BE5-A-08 + BE2-A-15 (twin part) | two identical DetailFetch enums + translation | DELETE | be match_history.rs, game_watcher.rs | ~22 L | none | n (lcu_client.rs only imports) | low | 90
- [B1] BE2-A-11 | get_collection_asset unused _backend param | DELETE | be game_watcher.rs, inproc.rs | ~4 L | none | n | low | 90
- [B1] BE2-A-02 (doc part) | game_watcher.rs header says "strictly read-only" but holds the LCU writes; helpers pub(crate) -> private | SIMPLIFY (doc) | be game_watcher.rs | ~0 L | none | n | low | 90. The game.cfg guard part is bucket 3.
- [B1] BE2-A-07 + B-05 | fetch_*/get_* pairs Value -> Option -> Value via null_to_none (+ deep copy) | SIMPLIFY | be game_watcher.rs, inproc.rs | ~35 L | none | n | low | 75+80
- [B2] BE2-A-10 + B-11 | CDragon meta caches (skins/icons/emotes/wards) never expire | WEAK | be game_watcher.rs (MetaCache) | ~0 L (+10) | fresher data after TTL | n | low | 65+65 (both agree). Test: refetch after TTL; old value kept on failure.

#### U16 backend host and window layer (backend side only)
- [B1] BE5-A-02 + B-02 (backend part) | hardening re-assert chain is a no-op in every production host | DELETE | be host.rs, overlay_window.rs, loadscreen_manager.rs; app desktop/host.rs | ~50 L | none | n (win_overlay.rs part is bucket 3) | low | 88+85
- [B1] BE5-A-03 + B-09 | probe_loading_target/primary_monitor on window traits, answered by the host | DELETE | be host.rs, overlay_windows.rs, loadscreen_manager.rs | ~45 L | none | n | low | 90+80
- [B1] BE5-A-10 | native bridge: window_label + connected params are constant | DELETE | be native_overlay_bridge.rs | ~10 L | none | n | low | 88 (moot if the bridge is retired, see Q-BRIDGE)
- [B1] BE5-A-13 | DesktopHost/HeadlessHost share 4 identical Host methods | SIMPLIFY | be inproc.rs, app desktop/host.rs | ~25 L | none | n | low | 75
- [B2] BE2-A-04 | Host::reset_fullscreen_hint forwards to a field the caller holds | DELETE | be host.rs, inproc.rs, desktop impl | ~10 L | edge: headless host now also resets | n | low | 85. Test: fullscreen hint resets on both hosts.

#### U17 backend events and storage
- [B1] BE5-A-04 + B-03 | EventBus lossy broadcast channel has no production reader | DELETE | be events.rs (+ tests re-pointed to subscribe_lossless) | ~70 L (+~150 test) | none | n | low-med | 85+80. Lossy-only tests go with the code; the rest are re-pointed, not dropped.
- [B1] BE5-A-07 + B-07 | shell_commands Emit callback + config_dir closure have one supplier | SIMPLIFY | be shell_commands.rs, inproc.rs | ~30 L | none (same bytes) | n | low | 80+80
- [B1] BE5-A-12 | pass-through wrappers sync_match_history, check_game_config, restore/set_borderless, store_backfill_match | SIMPLIFY | be match_history.rs, shell_commands.rs, riot_api.rs, inproc.rs | ~35 L | none | n (game_config only called) | low | 80
- [B2] BE5-A-11 | storage_initialize polls 1200 x 50 ms instead of waiting | OPTIMIZE | be inproc.rs, storage.rs | ~20 L | none (timeout text byte-identical) | n | low-med | 70. Test: ready signal wakes waiter; timeout text unchanged.
- [B2] BE5-A-09 | riot_backfill reports 403/429/storage failures as "already up to date" | WEAK (bug) | be riot_api.rs | ~0 L (+5) | yes: error lands in the existing error field | n (shape unchanged) | low | 85. Test: 403 on id list -> error field set. Moot if Q-RIOT retires the feature.

#### U18 backend augments
- [B1] BE3-A-02 | RatingStatus::Loading/Unavailable never constructed | DELETE | be augment_selection.rs | ~2 L | none | n | low | 88
- [B1] BE3-A-03 + B-06 | Deserialize derives + serde(default) on 9 selection types for one test | DELETE | be augment_selection.rs | ~30 L | none | n | low | 82+85
- [B2] BE3-A-01 + B-02 | Evidence::{Hidden,Resolved,Unknown} + Phase::Resolved only built by tests | DELETE | be augment_selection.rs (+tests) | ~120 L | none (JSON unchanged) | n | med | 75+80. Test: published JSON for all recorded sequences byte-identical; tests that pin unreachable states go only with the states.
- [B2] BE3-A-05 + B-07 | cfg(test) augment_in_mode/catalog_for_mode keep the refuted ID-1000 split (D-63) | DELETE | be augment_vision.rs (+1 test) | ~45 L | none | n | low | 80+80. The deleted test pins a rule D-63 refuted.
- [B2] BE3-B-10 | HideReason::ObservationStopped publishes nothing | DELETE | be augment_overlay.rs | ~12 L | one log line gone | n | low | 75
- [B1] BE3-A-06 | Capture::start_inner leftover param/Option | SIMPLIFY | be augment_capture.rs | ~12 L | none | n | low | 90. Windows compile.
- [B1] BE3-A-09 | Observation.game_minimized always false; state field dead | SIMPLIFY | be augment_selection.rs, augment_overlay.rs | ~12 L | none (wire field emitted as constant) | n | low | 75
- [B1] BE3-A-12 + B-12 | augment_catalog::entries keeps a per-locale in-flight map for a single key | SIMPLIFY | be augment_catalog.rs | ~10 L | none | n | low | 85+85
- [B2] BE3-A-07 + B-05 | take_newest generic over a pool size fixed at 1; 3 tests run buffers=2 | SIMPLIFY | be augment_capture.rs | ~60 L | none | n | med | 60+70. Test: the "why 1" reasoning stays documented in the kept test.
- [B2] BE3-A-10 + B-08 | two builders for the blitz source URL + string Context with dummy champ | SIMPLIFY | be augment_selection.rs, augment_provider.rs | ~25 L | none | n | low-med | 70+70. Test: pin exact URL strings first.
- [B2] BE3-B-11 | provider follows 3 redirects then rejects any redirected URL | SIMPLIFY | be augment_provider.rs | ~20 L | edge: error label 3xx vs mismatch | n | low | 70
- [B2] BE3-A-19 + B-09 | snapshot typed -> Value -> RawValue 4x/s; rate() clones snapshot for 3 keys | OPTIMIZE | be augment_overlay.rs, events.rs | ~10 L | none | n | low | 60+70. Test: published bytes identical.

#### U19 backend jungle and relic
- [B1] BE4-A-06 | small dead leftovers (Serialize derive, shadowed attrs, unread tuple slot, never-produced error, dup helper) | DELETE | be jungle_estimator.rs, jungle_tracker.rs | ~12 L | none | n | low | 90
- [B1] CORE1-A-02 + B-02 + BE4-A-01 + B-03 | R2 "provider" constants never adopted (LOST_AFTER_RANGE, CAMP_IDS dead; SOURCE, MIA_DANGER_SECONDS, valid_champion_key duplicated) | SIMPLIFY | core overlay/jungler.rs, jungle_route.rs; be jungle_route.rs, jungle_tracker.rs; app live/jungle_card.rs | ~15 L | none | n | low | 95+97+90+90 (four reviewers)
- [B1] BE4-A-02 | observer item_prices/detector two Options always set together; unreachable error | SIMPLIFY | be jungle_tracker.rs (cfg windows) | ~10 L | none | n | low-med | 85. Windows compile.
- [B1] BE4-A-04 | relic producer and validator agree only via duplicated literals (92.5 etc.) | WEAK | be relic_tracker.rs, core overlay | ~8 L | none | n | low | 80. Add one shared const + cross-crate test.
- [B2] BE4-A-07 | relic_vision Detector::new crop arg always derived | SIMPLIFY | be relic_vision.rs | ~6 L | none | n | low | 60
- [B2] BE4-B-14 | jungle_route Clock trait with one impl; double is_object check | SIMPLIFY | be jungle_route.rs | ~15 L | none | n | low | 60
- [B2] BE4-B-01 | relic tracker republishes an identical relic-timers event every second in non-ARAM games | OPTIMIZE | be relic_tracker.rs | ~5 L | edge: generation stops advancing in failed state | n | low | 85. Test: overlay revision high-water still correct.
- [B2] BE4-B-08 | each hold-key edge pays 2 SQLite reads + JSON parse before publish | OPTIMIZE | be scoreboard_probe.rs (hold_keys.rs unchanged) | ~0 L (+10) | none | n | low-med | 75. Test: pref change (app-storage-changed) invalidates the cache.
- [B2] BE4-B-09 | on_live evaluates header+HUD geometry twice per poll | OPTIMIZE | be jungle_tracker.rs, relic_tracker.rs | ~5 L | none | n | low | 85 (single-evaluation step only)
- [B2] BE4-B-15 | both observer threads wake 5x/s forever after first enable | OPTIMIZE | be jungle_tracker.rs, relic_tracker.rs | ~5 L | none | n | low | 70. Test: threads park when disabled, wake on enable.

#### U20 backend tests
- [B1] TAPPBE-B-12 | backend tests hand-build temp dirs though tempfile is a dev-dep | SIMPLIFY | be tests/warm_fallback.rs, item_freshness.rs, static_data.rs | ~20 L | none | n | low | 75
- [B2] TAPPBE-A-04 | versions_manifest_is_rechecked_only_after_the_ttl subsumed by the_ttl_counts_from_the_completion_moment | DELETE | be tests/static_data.rs | ~28 L | none | n | low | 70 (named pin)

### companion-core

#### U21 core overlay
- [B1] CORE1-B-09 | test-only accessors + fade draw log ship in the product build | DELETE (gate) | core overlay/jungler_page.rs | ~15 L | none | n | low | 80. Gate under test-support in both workspaces.
- [B2] CORE1-A-10 | Track.settled and Callouts.spoken written in product, read only by tests | DELETE | core overlay/loadscreen.rs, callouts.rs, tests/loadscreen.rs | ~12 L | none | golden JSON must stay unchanged (test writes settled into the compare) | low | 85. Test: loadscreen golden green without the field.
- [B1] CORE1-A-05 + B-11 | small duplicates: valid_unit/unit_point, heal_context_allowed == bridge_context_allowed, ISO date arithmetic, test-only exports | SIMPLIFY | core overlay/minimap_layer.rs, callouts.rs, timeline.rs | ~30 L | none | n | low | 90+80
- [B2] CORE1-B-03 | one camp table instead of timers::SR_LOCATORS + jungle_route::CAMPS | SIMPLIFY | core overlay/jungle_route.rs, timers.rs | ~100 L | none (order kept) | goldens must stay green unchanged | low | 85
- [B2] CORE1-B-04 | MinimapController keeps a second deep copy of the live payload | SIMPLIFY | core overlay/minimap_layer.rs | ~10 L | none | n | low-med | 80. Test: minimap replay goldens green.
- [B2] CORE1-B-07 | jungler.rs obj(x).cloned() deep-clones to read 2-3 scalars | OPTIMIZE | core overlay/jungler.rs | ~3 L | none | n | low | 90. Goldens unchanged.
- [B2] CORE1-A-09 + B-05 (part 1) | marker_badges builds all 22 targets before checking for markers (early return) | OPTIMIZE | core overlay/minimap_layer.rs | ~2 L | none | n | low | 85+90

#### U22 core live board and overlay cards
- [B1] CORE2-A-10 | PreviewState::cycle returns an unread bool | DELETE | core overlay_cards/preview.rs | ~4 L | none | n | low | 95
- [B1] CORE2-A-07 | CardView: 3 copies of the failed flag + one only tests read | DELETE | core overlay_cards/card.rs, app card.rs | ~10 L | none | n (golden untouched) | low | 85
- [B1] CORE2-A-04 + B-06 | next-buy target resolved twice (preview + live card); private legal() == item_allowed; manual_mode/flex_target/hotkey parser re-spelled | SIMPLIFY | core overlay_cards/preview.rs, live_board/next_buy.rs, board.rs | ~35 L | none | n (golden-replayed) | low | 85+85
- [B1] CORE2-A-05 + B-05 | overlay_cards/jungle.rs private copies of format/tr, GAME_STALE_MS, LIVE_STATUSES | SIMPLIFY | core overlay_cards/jungle.rs, overlay/jungler_page.rs | ~45 L | none | n | low | 85+85
- [B1] CORE2-A-08 | "same game" check duplicated in board.rs and mayhem.rs | SIMPLIFY | core live_board/board.rs, mayhem.rs | ~12 L | none | n | low | 90
- [B1] CORE2-A-09 | loadscreen::js_number duplicates callouts::js_number; loadscreen::read pass-through | SIMPLIFY | core overlay_cards/loadscreen.rs, overlay/callouts.rs | ~15 L | none | n | low | 80
- [B1] CORE2-A-11 (const part) | preview.rs private DDragon CDN const | SIMPLIFY | core overlay_cards/preview.rs, assets_url.rs | ~4 L | none | n | low | 90 (full icon-builder merge is bucket 4)
- [B1] CORE2-B-09 | 5 hard-coded card indices must match CARDS order, nothing pins it | WEAK | core overlay_cards/model.rs | ~0 L (+5 test) | none | n | low | 90. Add one const assertion test.
- [B2] CORE2-B-02 | mayhem::offer deep-clones the live payload before its cheap gates | OPTIMIZE | core live_board/mayhem.rs | ~3 L | none | n | low | 90
- [B2] CORE2-B-03 | matchup signature serializes the synergy payload every tick | OPTIMIZE | core live_board/board.rs | ~10 L | none | n | low-med | 80. Test: signature changes exactly when synergy changes.

#### U23 core builds and rec model
- [B1] CORE3-A-01 + B-09 + TCORE1-A-01 | core builds store + shape check (BuildData::parse, BuildStore, check_*) test-only; BuildError ungated | DELETE | core build.rs (+3 tests) | ~145 L | none | n | low | 90+92+x. Contradiction: TCORE1 also deletes to_json, CORE3 keeps it -> keep to_json unless no non-test caller.
- [B1] CORE3-A-02 + B-07 | export_text/export_item_set only for their own tests | DELETE | core builds_model/import.rs | ~70 L | none | n | low | 88+90
- [B1] CORE3-A-03 | 33 Serialize derives on detail-page view types, unused | DELETE | core rec_model/render.rs, runes.rs | ~40 L | none | n | low | 80
- [B1] CORE3-B-13 | Reason::ALL test fixture in product code | DELETE (gate) | core items/availability.rs | ~22 L | none | n | low | 90
- [B1] CORE3-A-07 + B-11 | builds_model::apply serializes + reparses the whole builds doc; unreachable fallback branches | SIMPLIFY | core builds_model.rs, build.rs | ~6 L | none (same Map key order) | n | low | 80+85
- [B1] CORE3-A-08 | RecView adopt_active == !adopt_hidden; render takes rec by value | SIMPLIFY | core rec_model/render.rs, chain.rs; 2 app sites | ~5 L | none | n | low | 75
- [B1] CORE3-A-10 | two builders for the recElem_<elem>_v1 key | SIMPLIFY | core rec_model/visibility.rs, prefs.rs | ~5 L | none | storage key bytes unchanged (add pin) | low | 85
- [B1] CORE3-A-11 + B-12 | MetaChain test-only conveniences (From<&str>, From<Result>, Option<Option<&str>>) shape the product signature | SIMPLIFY | core meta_chain.rs, tests/meta_chain.rs, catalog_loads.rs | ~12 L | none | n | low | 70+85
- [B1] CORE3-B-14 | ImportOutcome {ids} wrapper; mode_hides_runes alias | SIMPLIFY | core builds_model/import.rs, builds_model.rs | ~15 L | none | n | low | 85
- [B1] CORE3-B-15 | item_db_from_catalog_at clones each row before parse | OPTIMIZE | core builds_model/catalog.rs | ~0 L | none | n | low | 85
- [B2] CORE3-A-05 + B-01 | narrow-row item loader branch has no producer left | DELETE | core builds_model/catalog.rs (check tools/standalone/backend.js) | ~150 L (src+tests) | edge: a row without acquisition is skipped | n | med | 60+70. Test: standalone mock and app unit tests no longer send narrow rows.

#### U24 core draft board
- [B1] CORE3-B-10 | Request::invoke() ungated, only replay harnesses call it | DELETE (gate) | core draft_board/session.rs | ~13 L | none | n | low | 90
- [B2] CORE3-A-06 + B-03 | MatchContext::item_context typed -> JSON -> typed per tick; item_context_with clones whole context | SIMPLIFY | core draft_board/context.rs | ~10 L | none | n | low-med | 85+88. Test: equivalence test old vs new on the draft goldens.
- [B2] CORE3-B-04 | every live snapshot builds a whole BoardView just to read visible | OPTIMIZE | core draft_board/session.rs, live_board/board.rs | ~6 L | none | n | low | 90. visible() accessor only; equality-guard part is bucket 4.
- [B2] CORE3-B-05 | MatchContext::from_payload deep-clones the live payload to set championId | OPTIMIZE | core draft_board/context.rs | ~3 L | none | n | low | 88
- [B2] CORE3-B-06 | banner rebuilt twice per in-game snapshot | OPTIMIZE | core draft_board/session.rs | ~3 L | banner_refreshes counter +1 not +2 | n | med-low | 75. Test: counter expectation updated knowingly.

#### U25 core profile and trends
- [B1] CORE4-A-02 + B-03 | half of TrendsContext + 3 TrendsNext inputs never set/read; serde derives unused | DELETE | core trends.rs, trends/view.rs | ~50 L | none | n | low | 85+80
- [B1] CORE4-A-03 | sidebar::recap_model test-only twin with a different parser | DELETE | core profile_overview/sidebar.rs, tests/profile_overview.rs | ~10 L | none | n (tests re-pointed to product fn) | low | 85
- [B1] CORE4-A-04 | SparkShape re-models SvgShape; the only consumer converts | DELETE | core profile_overview/lp_chart.rs, app profile/lp_chart.rs | ~50 L | none | golden projection same | low | 90
- [B1] CORE4-A-10 | 3 unreachable arms in queue_label; queue.urf never shown | DELETE | core profile_history/row.rs | ~3 L | none | n (i18n key stays) | low | 85
- [B1] TCORE2-A-03 + B-07 + CORE4-A-09 | profile::pool_matches test-support twin + its test; the golden pins the product filter | DELETE | core profile.rs, tests/profile.rs | ~50 L | none | n | low | 85+85+65 (three reviewers)
- [B1] CORE4-A-05 + CORE5-A-09 + APP2-A-06a + APP2-B-08 | 6 copies of stored region/rank-or-default | SIMPLIFY | core champs_model.rs, profile_history/source.rs, page.rs; 3 app files | ~25 L | none | n | low | 85 (four findings)
- [B1] CORE4-A-12 + B-17 | perf_axes ungated and test-only; perf.rs repeats the formula | SIMPLIFY | core profile.rs, profile_history/perf.rs | ~13 L | none | n | low | 65+90
- [B1] CORE4-B-06 | game_context builds JSON from 3 typed args to re-read them | SIMPLIFY | core profile_history/row.rs | ~8 L | none | n | low | 85
- [B1] CORE4-B-05 | from_value(x.clone()) -> T::deserialize(&x) (same idiom as CORE3-B-15) | OPTIMIZE | core profile_overview/sidebar.rs, profile_history/data.rs | ~0 L | none | n | low | 85
- [B2] CORE4-A-08 | RankedEntry.prev_season_end_tier/division without reader | DELETE | core profile_overview/ranks.rs | ~12 L | re-serialized profile drops 2 keys | check cached-profile JSON / ipc roundtrip | low | 80. Test: profile cache roundtrip still loads old entries.
- [B2] CORE4-A-11 | Chart.js config echo (hover radius, line width, dataset label) in src for a test projection | DELETE | core trends/chart.rs, test | ~10 L | none | golden trends_view unchanged | low | 70
- [B2] CORE4-A-06 + B-01 + APP1-B-04 (serialize-once part) | match detail serializes typed participants to JSON for two &[Value] helpers | SIMPLIFY | core profile_history/detail.rs, profile.rs | ~25 L | none | golden dispatcher parses args (files unchanged) | low-med | 60+80+70. Test: detail golden cases green unchanged.
- [B2] CORE4-A-13 | two pub replace_tokens; profile adapter allocates a Vec to forward | SIMPLIFY | core profile_overview/mod.rs, champs_model.rs | ~9 L | none | n | low | 70
- [B2] CORE4-B-14 | Lang -> code -> Lang round trip into core formatters | SIMPLIFY | core profile_history/time.rs, profile.rs | ~15 L | none | golden dispatchers call from_code (keep) | low | 70
- [B2] CORE4-B-16 + APP2-B-10 | trends copies/rebuilds the whole champion table per action | SIMPLIFY | core trends.rs, page.rs, app champs/trends/mod.rs | ~25 L | none | n | low-med | 65+70 (two shards agree)

#### U26 core prefs and format
- [B1] TCORE2-A-08 + CORE5-A-08 + B-05 | test-only typed-prefs API in src (RelicTrackerSettings, rec_elem, set_bool, set_json) | DELETE | core prefs.rs, tests/prefs.rs | ~30 L | none | n | low | 85+65+70 (three reviewers)
- [B1] TCORE2-A-09 | prefs::keys::KEYS shipped but read only by a count test -> gate under test-support | SIMPLIFY | core prefs.rs | ~0 L | none | n | low | 80
- [B1] CORE5-A-12 | file headers describe the gone recorder / counts / contract.md | WEAK (doc) | core lib.rs, i18n.rs, prefs.rs | ~10 L | none | n | low | 95
- [B2] CORE5-A-04 | delete KEYS + 4 constants entirely (reviewers differ: gate vs delete) | DELETE | core prefs.rs, tests/prefs.rs | ~120 L | none | key names unchanged | low-med | 72. Contradiction with TCORE2-A-09 (gate): do the gate first, delete only if the owner does not want the catalog as documentation.
- [B2] CORE1-A-07 + CORE5-B-07 | overlayHold_v1 has two readers with different tolerance: one bad entry voids all holds in the overlay | WEAK (bug) | core overlay/panels.rs, prefs.rs, ov store.rs | ~40 L | edge (malformed stored values only) | storage key read only | med | 80+x. Test first: one malformed entry keeps the others.
- [B2] CORE5-A-07 | English relative time via a stringly unit in format.rs vs relative_time.rs | SIMPLIFY | core format.rs, relative_time.rs | ~30 L | none | golden time_ago cases stay green | low | 70

#### U27 core tests: duplicate and can't-fail tests
- [B1] TCORE1-B-01 | frontend_backend_share_mode_cases + fixtures/mode-context.json == golden fixture-01..26 | DELETE | core tests/context.rs, tests/fixtures/mode-context.json, docs/APP_TESTS.md | ~20 L + 1 file | none | n | low | 85. Pin: context_reproduces_the_js_golden.
- [B1] TCORE2-A-01 + B-06 | profile.rs::teammates_filter_sort_and_dedupe pinned twice by profile_overview.rs | DELETE | core tests/profile.rs | ~43 L | none | n | low | 90+90. Pin: teammate_cards_keep_threshold_order_and_unknown_results.
- [B1] TCORE2-A-11 + B-09 | every_language_is_covered_by_the_golden only inspects the frozen golden; local lang_of copy | DELETE | core tests/relative_time.rs | ~19 L | none | n | low | 70+75 (R2 deleted the same kind)
- [B1] TCORE2-B-08 | profile_scalars_measure_zero_and_reject_unknown: all but one assertion are golden cases | SIMPLIFY | core tests/profile.rs | ~22 L | none | n | low | 85. Keep the one non-golden assertion.
- [B1] TCORE1-A-06 | two hand-rolled golden loops duplicate common::check | SIMPLIFY | core tests/assets_url.rs, builds_model.rs | ~15 L | failure wording only | n | low | 85
- [B1] TCORE2-A-06 | golden harness helpers re-implemented in 6 files instead of tests/common | SIMPLIFY | core tests (6 files) | ~45 L | failure messages only | n | low | 85
- [B1] TCORE1-B-05 | count guards against frozen goldens are lower bounds -> exact (18 sites) | WEAK (test) | core tests, common::check | ~0 L | none | golden read only | low | 85
- [B2] TCORE1-A-02 | 7 golden-coverage tests / id lists (read fixture only) -> exact case count in the replay tests | DELETE | core tests/overlay_item_diff_view.rs, overlay_skills.rs, overlay_t*.rs | ~190 L | none | golden read only | low | 80. Do after TCORE1-B-05 so exact counts replace them.
- [B2] TCORE2-A-02 + B-10 (1) | english_stays_the_string_the_format_module_pins cannot fail | DELETE | core tests/relative_time.rs | ~16 L | none | n | low | 90+80. B calls it an owner question -> lowered from B1. Pin: golden format timeAgo cases.
- [B2] TCORE2-B-10 (2) | second can't-fail test in profile_overview.rs | DELETE | core tests/profile_overview.rs | ~15 L | none | n | low | 80
- [B2] TCORE2-B-04 | matchBadges harness feeds the expected mode back as input (mode half never checked) | WEAK (test) | core tests/profile.rs | ~15 L | test stricter | golden read only | low | 85. May surface a real mismatch.
- [B2] TCORE2-B-05 | badges_stay_within_two_and_respect_the_mode repeats 4 golden badge cases | DELETE | core tests/profile.rs | ~31 L | none | n | low | 85. Only after TCORE2-B-04 so the golden checks mode.
- [B2] TCORE2-A-10 | core test include_str!s app CSS (profile.css/tokens.css) -> move test to the app | SIMPLIFY | core tests/profile_collection.rs -> app tests | ~0 L | none | n | low | 70

#### U28 core tests: golden caching
- [B1] TCORE1-A-03 | overlay_cards.rs parses a 1.67 MB golden 25x per run -> OnceLock | OPTIMIZE (test) | core tests/overlay_cards.rs | ~0 L (+5) | none | golden read only | low | 85
- [B1] TCORE1-A-04 + A-05 + B-06 | preview item catalog re-read/normalized per golden case (~400x), 4 copies; one apply_edits | OPTIMIZE (test) | core tests/common/mod.rs, overlay_wards_panel.rs, overlay_next_buy.rs, overlay_item_diff_view.rs | ~45 L | none | n | low | 80+80+75
- [B1] TCORE2-A-07 + B-02 + B-03 | large goldens parsed once per test (profile_history 20x1.6 MB, profile_collection 7x2.9 MB, profile_pool 4x) -> OnceLock | OPTIMIZE (test) | core tests/profile_history.rs, profile_collection.rs, profile_pool.rs, relative_time.rs | ~0 L (+15) | none | golden read only | low | 65+90+90

### companion-ipc

#### U29 ipc
- [B1] IPCWIN-A-03 + B-01 | 5 empty arg structs serialising {}; 3 with no user at all | DELETE | ipc commands.rs, ov backend_pipe.rs | ~20 L | none (same bytes {}) | n (command names unchanged) | low | 95+95
- [B1] IPCWIN-A-06 | OverlayControlPayload without product reader; backend keeps an identical twin | SIMPLIFY | ipc payloads.rs, be state.rs, ipc tests/roundtrip.rs | ~15 L | none (JSON identical) | n | low | 75
- [B1] IPCWIN-B-09 | serve/serve_inner/Option<W> collapse | SIMPLIFY | ipc protocol/session.rs | ~15 L | none | n | low | 85
- [B1] IPCWIN-B-06 | forbid(unsafe_code) off for the whole crate on Windows | WEAK | ipc lib.rs | ~2 L | none | n | low | 90. deny at root, allow only on the pipe module.
- [B2] IPCWIN-A-07 + B-03 | command names cross the session as free strings; 4 overlay literals unchecked | SIMPLIFY | ipc protocol/session.rs, ov writes.rs, WriteHost fakes | ~10 L | none on the wire | n (names byte-identical) | low | 60+80. Test: names compared against companion-ipc constants.
- [B2] IPCWIN-A-01 | strict Hud fields (bool/i64) fail on null -> the whole live snapshot is unparseable when game.cfg lacks a HUD key (in-game state lost) | WEAK (bug) | ipc payloads.rs | ~6 L | yes: fixes lost in-game state | JSON shape unchanged (deserialize only widened) | low | 85. Test: live payload with hud nulls parses, inGame true.
- [B2] IPCWIN-B-08 | one oversized reply ends the whole overlay session; server never checks the line limit | WEAK | ipc protocol/session.rs | ~8 L | edge: per-request error instead | n | low | 60. Test: >4 MiB reply fails only its request.

#### U30 ipc tests
- [B1] TAPPBE-A-02 + B-02 | the_pipe_carries_the_session_codec_unchanged touches no pipe | DELETE | ipc tests/pipe_windows.rs | ~11 L | none | n | low | 90+90. Pin: tests/protocol.rs hello_is_exchanged_in_the_pinned_wire_form.
- [B1] TAPPBE-B-10 | roundtrip test cites emit sites that no longer exist | WEAK (doc) | ipc tests/roundtrip.rs | ~0 L | none | n | low | 80
- [B2] TAPPBE-A-03 + B-03 | a_client_with_the_wrong_pid_is_rejected idles 8 s every Windows run | OPTIMIZE (test) | ipc tests/pipe_windows.rs | ~0 L | none | n | low-med | 70+80. Keep the "nothing accepted" assertion.
- [B2] TAPPBE-B-09 | responses_are_matched_by_id_even_when_reordered depends on a 20 ms head start and passes without reorder | WEAK (test) | ipc tests/protocol.rs | ~0 L | none | n | low | 75. Test must fail if ids are ignored.

#### U31 shared test helpers
- [B1] TAPPBE-A-06 | assert_json_close copied in core and ipc tests (#[path] include) | SIMPLIFY | ipc tests/common/mod.rs, core tests/common/mod.rs | ~35 L | none | n | low | 80
- [B2] TAPPBE-A-07 | leftover duplicated test helpers (builds_ssr fixtures vs preview_support, listeners_of, env helpers) | SIMPLIFY | app tests/*.rs, tests/common | ~50 L | none | n | low | 70

### companion-overlay

#### U32 overlay store, gate, bridge frame
- [B1] OV1-A-01 + B-07 | Parsed<T> fields enabled/revision never set, key computed and unread | DELETE | ov store.rs | ~32 L | none | n | low | 85+85
- [B1] OV2-A-06 + B-10 + TOV1-B-08 | test-only pub fns ungated (bridge_frame::payload, minimap::peek_frame, theme::read_system_faces_from) -> gate under test-support | DELETE (gate) | ov bridge_frame.rs, minimap.rs, theme.rs | ~30 L | none | n | low | 90+85+75. If TOV1-B-07 (U35) lands first, payload can go entirely.
- [B1] OV1-A-02 + B-10 | bridge_frame expiry margin/rounding copy (R2 said merged; not on HEAD) | SIMPLIFY | ov bridge_frame.rs, app.rs | ~6 L | none | n | low | 90+90
- [B1] OV1-A-04 + B-09 | PanelGate zero-sized struct with forwarders -> free fns | SIMPLIFY | ov gate.rs, tests/gate.rs (54 refs) | ~25 L | none | n | low | 70+75 (agree)
- [B1] OV1-A-09 + B-08 | small dups: MAX_SAFE_INTEGER x2, ItemPart enum, save_pref alias of save_panel_pos | SIMPLIFY | ov gate.rs, store.rs, catalog.rs, app.rs, cli.rs | ~30 L | none | n | low | 75+85
- [B2] OV1-A-06 + B-11 | catalog backoff "monotonic" Clock trait reads the wall clock | WEAK (bug) | ov catalog.rs | ~5 L | edge: clock step no longer stalls retries | n | low | 60+75. Test via with_clock: wall step back does not stall.
- [B2] OV1-B-01 | frame copy deep-clones PrefStore + JunglerPage several times/s (use Arc::make_mut) | OPTIMIZE | ov store.rs | ~10 L | none | n | low | 75. Test: store revisions/snapshots identical.

#### U33 overlay CLI and selftest
- [B2] OV1-B-06 | selftest MousePassthrough phases test an unused mechanism | DELETE | ov selftest.rs | ~35 L | selftest report loses passthrough.* | n | low | 65. Windows CI selftest must stay green.
- [B2] OV1-B-14 | non-Windows --selftest + doubled speech guard have no caller | DELETE | ov selftest.rs, cli.rs | ~60 L | Linux --selftest prints "requires Windows" | n | low | 60 (owner: Linux not important)
- [B2] OV1-A-05 | pipe plumbing: PipeBackend one-field forwarding layers | SIMPLIFY | ov backend_pipe.rs, cli.rs | ~40 L | none (startup command JSON identical) | n | low-med | 60. Test: startup command bytes pinned.
- [B2] OV1-B-05 | SAPI engine starts synchronously on the UI thread before the window, for every user | OPTIMIZE | ov cli.rs, speech.rs | ~5 L | none (move to pipe thread) | n | low | 60. Windows selftest-speech.

#### U34 overlay fonts and theme
- [B1] TOV2-A-03 | delete theme::install_fonts and per-call disk reads of fonts the product already embeds | SIMPLIFY | ov theme.rs, tests/common/helpers.rs | ~45 L | none (same bytes) | n (snapshots unchanged) | low | 85
- [B1] TOV1-A-11 | font-install tests live in panel_minimap_layer.rs; one is a subset of its neighbour; second definitions_after | SIMPLIFY | ov tests/panel_minimap_layer.rs -> tests/fonts.rs | ~60 L | none | n | low | 80
- [B2] OV2-A-02 | 6 theme tokens + JunglerPalette.muted_text unread in product; item-diff GOLD duplicates Theme.gold | DELETE | ov theme.rs, panels/item_diff_scoreboard.rs, tests | ~15 L | none | golden overlay_theme.json file unchanged, but its assertion rows for those tokens drop | low | 80. Test: theme golden test still checks every remaining token.
- [B2] OV2-A-01 + B-02 | Arial Bold read/probed/registered twice; JetBrains Mono copied to the heap | OPTIMIZE | ov theme.rs | ~10 L | none (family order kept) | n (snapshots must not change) | low | 85+85. Snapshot run on lavapipe + Windows check.

#### U35 overlay panels and icons
- [B1] OV2-B-03 | layout::Stack state for exactly one panel; advance never moves | DELETE | ov layout.rs, app.rs | ~30 L (+3 tests) | none | n | low | 90. The 3 advance tests go with the code they test.
- [B1] TOV1-A-07 + OV2-B-08 | LoadscreenWindow::with_motion_source + reduced_motion field only tests set | DELETE | ov panels/loadscreen.rs, tests/panel_loadscreen.rs | ~22 L | none | n | low | 80+80. Tests use set_system_reduced_motion instead.
- [B1] OV2-B-09 | two hand copies of paint_labelled_text | SIMPLIFY | ov panels/skills.rs, timers.rs | ~20 L | none (keep Id salts, fallback colour) | snapshots must stay byte-identical | low | 85
- [B2] TOV1-B-07 | minimap-publish test checks a test-only peek, not what the shell publishes | WEAK (test) | ov tests/panel_jungle_route.rs, src/bridge_frame.rs | ~28 L | none | n | low | 75. Test gets stronger: observe Shell::publish_minimap.
- [B2] OV2-A-04 + B-06 | a failed icon is never retried for the overlay lifetime | WEAK (bug) | ov icons.rs | ~0 L (+10) | yes: retry after back-off | n | low | 60+70. Test: transport error retried after back-off; decode error stays failed.

#### U36 overlay tests: duplicate and can't-fail tests
- [B1] TOV1-A-01 | 6 UI-language model tests in next_buy/skills repeat store.rs + the shell tests | DELETE | ov tests/panel_next_buy.rs, panel_skills.rs | ~75 L | none | n | low | 85 (pins named)
- [B1] TOV1-A-02 | two next-buy hotkey tests are strict prefixes of presses_build_on_each_other_like_the_js_handler_runs | DELETE | ov tests/panel_next_buy.rs | ~28 L | none | n | low | 90
- [B1] TOV1-A-03 | two timers gate tests are cases of the overlay_timeline_gates golden replay | DELETE | ov tests/panel_timers.rs | ~57 L | none | n (golden only read) | low | 85
- [B1] TOV1-A-04 | two jungle-route tests re-assert what the full golden replay compares | DELETE | ov tests/panel_jungle_route.rs | ~27 L | none | n | low | 85
- [B1] TOV1-A-06 | two jungler tests assert only the golden file, no product code | DELETE | ov tests/panel_jungler.rs | ~20 L | none | n | low | 80
- [B1] TOV1-A-09 (+ B-03 part) | panel_skills repeats next_buy's plate-padding check on the same re-exported constant | DELETE | ov tests/panel_skills.rs | ~8 L | none | n | low | 90
- [B1] TOV2-A-04 + B-08 | tautological MARKER_CAP == 32 test; core test the_frame_holds_at_most_thirty_two_markers pins the behaviour; narrow the pub | DELETE | ov tests/bridge_frame.rs, core overlay/minimap_layer.rs | ~5 L | none | n | low | 90+85
- [B1] TOV2-A-01 | test-only loader catalog::load_item_db/Loaded and the tests that only exercise it | DELETE | ov src/catalog.rs, tests/catalog.rs | ~120 L | none | n | low | 80. ~20 test lines ported to the real CatalogSync path.
- [B2] TOV1-A-05 | 3 augment-badge tests pinned by the core golden + frozen snapshots of the same rig | DELETE | ov tests/panel_augment_badges.rs | ~40 L | none | n (snapshots only read as pins) | low-med | 75. The 4k shell test also checks AccessKit labels: move that assertion before deleting.
- [B2] TOV1-B-03 (rest) | remaining assertions that only read the frozen legacy-overlay.css fixture (next_buy, minimap_layer, wards) | DELETE | ov tests/panel_*.rs | ~60 L | none | n (fixture stays; deleting the fixture file is Q-LEGACYCSS) | low | 70. The assert_eq!(constant, literal) halves stay.

#### U37 overlay tests: shared helpers
- [B1] TOV1-A-08 | QuietShell duplicates common::NoShell; empty finish_move_mode overrides repeat the trait default | DELETE | ov tests/panel_wards.rs, panel_next_buy.rs, panel_skills.rs | ~12 L | none | n | low | 95
- [B1] TOV1-A-13 + B-04 + B-05 + TOV2-A-05 + B-12 | token-identical helpers copied across files: rule(), manifest_like(), play(), TestClock x3, origin_of, hello encoder, NoEvents | SIMPLIFY | ov tests/common, panel_*.rs, catalog.rs, replay mods | ~200 L | none | n (snapshots byte-identical, verify by running) | low | 85+80+85+80+80 (five findings, two shards)
- [B1] TOV1-B-06 | common_png() == png_of(22, gold); a third encoder in icons.rs | SIMPLIFY | ov tests/panel_next_buy.rs, panel_wards.rs, tests/icons.rs | ~25 L | none (same bytes) | n | low | 85
- [B2] TOV1-A-14 | augment-badge Rig rebuilds the clock pair common::HandClock provides | SIMPLIFY | ov tests/panel_augment_badges.rs, tests/common | ~30 L | none | n | low | 70. Needs one step_wall_back on HandClock.
- [B2] TOV1-A-12 + B-09 | ~870 lines of CatalogSync tests in panel_skills.rs with extra host doubles + clock -> move to catalog.rs | SIMPLIFY (move) | ov tests/panel_skills.rs, tests/catalog.rs | ~120 L | none | n | med (large move) | 65+60 (two reviewers agree). Move byte-for-byte; same test count after.

#### U38 overlay tests: golden caching and speed
- [B1] TOV2-B-01 | jungler_replay re-reads and re-parses its 1.56 MB golden on every case() call -> LazyLock | OPTIMIZE (test) | ov tests/jungler_replay/mod.rs | ~0 L (+10) | none | n | low | 90
- [B1] TOV2-B-02 | cached replay goldens deep-cloned whole to pick one case | OPTIMIZE (test) | ov tests/minimap_replay, jungle_route_replay, common/helpers.rs | ~25 L | none | n | low | 85
- [B1] TOV2-B-05 | font_render recomputes an invariant reference render 21x inside the damage loop | OPTIMIZE (test) | ov tests/font_render.rs | ~3 L | none | n | low | 90
- [B1] TOV2-B-06 | preview_runtime() re-reads/re-parses ~380 KB ~200x per run -> LazyLock | OPTIMIZE (test) | ov tests/common/helpers.rs | ~0 L (+5) | none | n | low | 80
- [B2] TOV2-B-07 (sleep part) | hydration tests sleep 50 ms per hydrate | OPTIMIZE (test) | ov tests/hydration.rs | ~3 L | none | n | low | 65. Paused-clock part is bucket 4.

### Cross-crate test build

#### U39 one test binary per crate (do one crate at a time, measure)
- [B2] TOV2-A-02 + B-03 + TCORE1-B-03 + TOOLING-B-05 | ~100 integration test binaries each link the heavy graph (overlay 36, core 44) -> autotests=false + one [[test]] per crate | OPTIMIZE (build) | ov Cargo.toml + tests/*.rs headers; core Cargo.toml + tests/all.rs | ~50 L | test names gain a module prefix; tests share one process | n (mapping-check unaffected) | med | 65+70+70+70 (three shards). Test: same test count per crate; measure link time before/after; watch the 2-3 files with statics.

### Playwright and preview tooling

#### U40 Playwright specs and config
- [B1] PW-A-01 + B-02 + TOOLING-B-06 | next-parity.json title lists are provably == "all"; delete the title-grep machinery | DELETE | tests/preview/next-parity.json, scripts/next-parity.cjs, its node tests, playwright config | ~280 L | none for selection; "register new title" ritual gone | n | low | 90+85+x
- [B1] PW-B-12 | tautological event test + fixed 600 ms sleeps in runtime-contract spec | DELETE | tests/preview/runtime-contract.spec.js | ~10 L | none | n | low | 75. Pin: standaloneBackend() test.
- [B1] PW-A-07 | interaction-contract.spec.js re-implements the fixture axeScan | SIMPLIFY | tests/preview/interaction-contract.spec.js | ~12 L | none | n | low | 85
- [B1] PW-A-08 (+ B-08 part) | playwright.config knobs never in effect (CI retries, html reporter, standalone project in the main config) | SIMPLIFY | playwright.config.js | ~12 L | bare `npx playwright test` no longer runs standalone | n | low | 80
- [B1] PW-B-11 | line-number refs in interaction-manifest reasons drifted and are unchecked | WEAK (doc) | tests/preview/interaction-manifest.js | ~0 L | none | n | low | 90. Replace file:line by test titles.
- [B2] PW-A-06 + B-05 | get_app_version is mock-only; versions.spec tests the mock against itself | DELETE | tools/preview/mock-bootstrap.js, tests/preview/versions.spec.js, next-parity.json, be tests/contract.rs MOCK_ONLY | ~20 L | none | n | low | 80+80. Replacement pin first: settings_ssr asserts About shows CARGO_PKG_VERSION.
- [B2] PW-A-02 | collapse 34 app:<file> projects into one | OPTIMIZE | playwright.config.js, scripts/next-test.mjs | ~200 L | project names in docs change | n | med | 70. After PW-A-01; same spec count must run.

#### U41 preview and standalone mocks
- [B1] PW-A-03 + B-01 | 11 native-only overlay scenarios + builders in fixtures.js + mock clock with no consumer | DELETE | tools/preview/fixtures.js, mock-bootstrap.js, tests/preview/preview.spec.js | ~300 L | /?preview=<w2..> falls back | n | low | 85+85
- [B1] PW-A-04 + B-04 | mock window.fetch interception for DDragon/CDragon is dead | DELETE | tools/preview/mock-bootstrap.js | ~25 L | none | n | low | 85+85
- [B1] PW-A-09 | dead cross-tab overlay-control storage listener in the mock | DELETE | tools/preview/mock-bootstrap.js | ~5 L | none | n | low | 75
- [B2] PW-A-05 + B-03 | standalone backend answers relic/jungle snapshots in shapes the product rejects; reuse the builders | WEAK (bug in test artefact) | tools/standalone/backend.js | ~28 L | standalone cards hydrate | n | low | 75+85. Test: standalone page shows the relic/jungle cards.

#### U42 Playwright speed
- [B1] PW-B-07 (a) | 150 ms mount-gate beacon effect also ships in desktop -> gate to wasm32 | OPTIMIZE | app app.rs, vite.next.config.mjs | ~5 L | none | n | low | 80. Part (b) is bucket 4.
- [B2] PW-B-06 | minutes of real-clock waiting in pet/draft specs; use page.clock | OPTIMIZE (test) | tests/preview/next/pet-life.spec.js, draft specs | ~0 L | none | n | med (timing) | 60. Each converted spec must still fail when its timer is broken.

### Manifests, scripts, CI

#### U43 manifests and dependencies
- [B1] APP1-A-02 + APP4-B-05 + TOOLING-A-02 + B-07 | web-time is an unused dependency of companion-app | DELETE | crates/companion-app/Cargo.toml (+ its Cargo.lock) | ~5 L | none | n | low | 95 (five findings)
- [B1] APP4-A-14 + TOOLING-A-05 | tokio features sync/net unused in companion-app | DELETE | crates/companion-app/Cargo.toml | ~2 L | none | n | low | 85+85
- [B2] BE5-A-14 + B-14 + TOOLING-A-04 | 5 backend windows-crate features with no symbol (Win32_Security*, Pipes, Accessibility...) | DELETE | crates/companion-backend/Cargo.toml | ~5 L | none | n | low | 60+70+85 (three reviewers). Kept in B2 only because it needs `cargo check --target x86_64-pc-windows-msvc -p companion-backend` (Windows CI).

#### U44 npm scripts and root files
- [B1] TOOLING-A-06 | npm script sync:latest has no caller | DELETE | package.json | ~1 L | npm run sync:latest gone | n | low | 90
- [B1] TOOLING-A-07 + B-08 | repo-root kittest.toml never read by any gate | DELETE | kittest.toml (+ comment in overlay kittest.toml) | ~22 L | hand run from the root falls back to defaults | n (snapshots unchanged) | low | 75+80
- [B2] TOOLING-A-03 + B-12 | standalone --check / source hash / standalone:check script with no caller | DELETE | scripts/build-standalone.mjs, package.json | ~45 L | standalone page loses data-source-hash | n | low | 75+65. Ask Michel in one line whether he runs it by hand.

#### U45 CI workflow and gates.sh
- [B1] TOOLING-B-04 | cargo audit duplicates cargo deny advisories | DELETE | scripts/gates.sh, .github/workflows/verify.yml | ~8 L | none | n | low | 80
- [B1] TOOLING-B-15 | gates.sh: dead NEUTRAL_CRATES guard, stale comment, empty doctest passes | SIMPLIFY | scripts/gates.sh, verify.yml | ~6 L | none | n | low | 80
- [B1] TOOLING-A-09 | CI fmt: root checked twice, app fmt only behind the Linux tests | SIMPLIFY | verify.yml, scripts/gates.sh | ~4 L | CI now catches unformatted app code on Windows | n | low | 80
- [B2] TOOLING-A-08 | native-smoke CI job downloads Chromium though the CDP smoke launches none | OPTIMIZE (CI) | verify.yml | ~2 L | none | n | low | 70. One green CI run proves it.
- [B2] TOOLING-A-10 + B-11 | toolchain version written 5x in verify.yml; dead cache entry; extra components | SIMPLIFY | verify.yml, rust-toolchain.toml | ~10 L | none | n | low | 65+70. Runner rustup must support no-arg install.
- [B2] TOOLING-B-09 | CI never lints the shipped feature set (no test-support) or the wasm target | WEAK | verify.yml, gates.sh | ~0 L (+4) | none | n | low | 75. May surface dead code (that is the point).
- [B2] TOOLING-B-10 | paths-ignore docs/** and **.md skips pushes whose Markdown is a test input (mapping-check, names.rs) | WEAK (bug) | verify.yml | ~1 L | doc-only pushes run CI | n | low | 85

## Bucket 3: owner questions (for Michel)

Format: ids | what | files | lines | touches | confidence. Then the question in German and what a yes deletes or changes. Related findings are bundled into one question.

### Urgent
- **Q-SEASON** BE2-A-01 + B-01 | season labels hard-coded 2026/2025, wrong from the next season start (about 4 weeks) | be game_watcher.rs | ~10 L | visible after rollover; wire shape same | 90+85
  Frage: Die Saison-Beschriftungen sind fest auf 2026/2025 programmiert und stimmen ab dem nächsten Saisonstart nicht mehr. Sollen wir die Saison künftig aus dem Datum (oder aus den Daten des Clients) ableiten? Ja = Beschriftung wechselt automatisch; du sagst uns, nach welcher Regel (Datum oder Client-Daten).

### Boundary files (lcu_client.rs, live_client.rs, hold_keys.rs, game_config.rs, win_overlay.rs)
- **Q-LCU** BE2-A-03, A-12, A-13, A-15 + B-15 (shim part), B-08, B-10 | lcu_client.rs cleanups: AppState.game_started written 4x and never read; two one-field wrapper structs; emit_status source always "lcu"; game_context.rs forwarding shim; blocking disk/registry probes on async threads; idle backoff not reset when the lockfile appears | be lcu_client.rs, state.rs, loadscreen_manager.rs, game_context.rs, host.rs | ~90 L | boundary lcu_client.rs; B-10 connects up to 25 s sooner | 60-90
  Frage: Dürfen wir in lcu_client.rs aufräumen (totes Feld, zwei Hüllen-Structs, einen festen Parameter, eine Weiterleitungsdatei entfernen; Dateizugriffe aus dem Async-Thread nehmen; Wartezeit zurücksetzen, sobald die Lockfile da ist)? Ja = ca. 90 Zeilen weniger, Verbindung zum Client nach dem Start bis zu 25 s schneller, sonst kein sichtbarer Unterschied.
- **Q-GAMECFG** BE2-A-05, A-06, A-08 + B-03, A-02/B-02 (guard part) | game_config.rs: one test can never fail and probes the real machine; parse tests go through cwd files + global cache + lock; per-tick info! logs and a LOG_DIRECTIVE exception; the game.cfg write path has no guard or log | be game_config.rs, lib.rs | ~95 L | boundary game_config.rs | 70-90
  Frage: Dürfen wir die Tests in game_config.rs vereinfachen (einen Test streichen, der nie fehlschlagen kann und deinen echten Rechner abfragt) und die Logzeilen bei jedem Tick entfernen? Und soll das Schreiben in game.cfg eine Sicherung und einen Logeintrag bekommen? Ja = ca. 95 Zeilen weniger, ruhigere Logdatei, Schreiben in game.cfg nachvollziehbar.
- **Q-LOCKFILE** BE2-A-09 + B-07 | lockfile discovery: 36 hard-coded paths; the registry is not used | be lcu_client.rs, game_config.rs | ~20 L | boundary; more installs found | 85/60
  Frage: Der Client wird nur über 36 fest eingetragene Pfade gefunden. Sollen wir zusätzlich den Installationsort aus der Registry lesen? Ja = Installationen an ungewöhnlichen Orten werden gefunden; die Liste kann kürzer werden.
- **Q-WINLAYER** BE5-A-01 + B-01, BE5-A-02/B-02 (win part) + IPCWIN-A-02 + B-02, IPCWIN-A-04 | window layer: OverlaySwitch/LoadscreenSwitch/NoWindow/NoShellWindow + shell-to-native handover carry one live case; Alt-Tab hardening in win_overlay.rs unreachable; twin types RectPx/LoadingTarget with hand conversions | be overlay_windows.rs, host.rs, inproc.rs, loadscreen_manager.rs, startup.rs; app desktop/host.rs; win win_overlay.rs | ~460 L | boundary win_overlay.rs | 80-88 (four reviewers)
  Frage: Rund um die Overlay-Fenster gibt es Umschalter und Härtungs-Code, der in der echten App nie läuft. Dürfen wir das löschen, auch die Teile in win_overlay.rs? Ja = ca. 460 Zeilen weniger, keine sichtbare Änderung; wir testen auf Windows (Overlay, Ladebildschirm, Alt-Tab).
- **Q-LIVEPOLL** BE2-B-06 | one failed live poll is treated as "game ended" (cards flicker) | be live_client.rs | ~5 L | boundary; visible | 55
  Frage: Ein einziger fehlgeschlagener Abruf der Live-Daten gilt als Spielende, die Karten können kurz verschwinden. Sollen erst zwei Fehlschläge hintereinander zählen? Ja = kein Flackern, Spielende wird bis zu 1 s später erkannt.
- **Q-HOLDKEYS** BE2-B-12 | hold-key poller samples keys system-wide also outside the game | be hold_keys.rs, ipc payloads.rs | ~5 L | boundary | 55
  Frage: Die Halte-Tasten werden auch außerhalb des Spiels systemweit abgefragt. Sollen wir das nur während eines Spiels tun? Ja = keine Tastenabfrage mehr auf dem Desktop.
- **Q-TUNGSTENITE** TOOLING-B-14 | shipped exe carries two tungstenite versions (0.23 backend, 0.28 via dioxus) | be Cargo.toml, lcu_client.rs | ~5 L | boundary | 70
  Frage: Die App enthält die WebSocket-Bibliothek in zwei Versionen. Dürfen wir das Backend auf die neuere heben (kleine Änderung in lcu_client.rs)? Ja = kleinere exe, eine Version weniger zu pflegen.
- **Q-AUGPICKS** BE3-A-11 + B-04 | augment_picks builds its JSON by hand next to the typed ipc AugmentPicksPayload | be augment_picks.rs, lcu_client.rs | ~45 L | seam + boundary | 55+65
  Frage: Die Augment-Auswahl baut ihr JSON von Hand, obwohl es einen fertigen Typ dafür gibt. Dürfen wir den Typ verwenden (Bytes bleiben gleich, per Test geprüft)? Ja = ca. 45 Zeilen weniger.

### Goldens and frozen snapshots
- **Q-I18N** CORE5-A-01 + B-01 + APP2-A-09, CORE5-B-06 + TCORE1-B-02, CORE5-A-05 + B-03 | 36-37 i18n keys no product reads + 7 read only by test lists; dict-key-count golden (995) was "recorded from JS" but is now hand-edited and pins nothing; settings_model::extra_text is a second translation table for 5 keys | core assets/i18n.json, tests/golden/i18n.json, tests/i18n.rs, settings_model.rs; app tests | ~330 L | golden (count) | 75-88
  Frage: Im Übersetzungskatalog stehen etwa 40 Texte, die die App nie anzeigt, und eine kleine zweite Übersetzungstabelle. Dürfen wir die Texte löschen, die Tabelle in den Katalog ziehen und die Zahl der Schlüssel im Golden anpassen (oder diesen Zähltest ganz streichen)? Ja = ca. 330 Zeilen weniger, Anzeige unverändert.
- **Q-GOLDSPEC** CORE3-B-16, CORE1-A-06, CORE2-A-12 + B-10, CORE5-A-10 | meta question: are the JS-recorded goldens still the spec, or the shipped Rust behaviour? Code exists only so frozen goldens can replay it (describe_jungler/fade_plan/points twins, project_world, OverlayControl::disposed, pet Grid.quiet, EYES_WIDE...) | core overlay/jungler.rs, jungle_route.rs, minimap.rs, overlay_control.rs, pet.rs | ~500 L | goldens | 60-95
  Frage: Ein Teil des Codes existiert nur noch, damit eingefrorene Goldens aus der alten JS-Version durchlaufen. Gilt künftig das, was die Rust-App wirklich ausliefert, als Maßstab? Ja = wir dürfen golden-only Code und die zugehörigen Golden-Fälle löschen (ca. 500 Zeilen); jeder Fall einzeln mit Begründung. Nein = alles bleibt, wir markieren es nur.
- **Q-GOLDHARNESS** CORE1-A-03 + B-06, CORE1-A-04 + B-08, CORE4-A-01 + B-04, CORE4-A-07 + B-02, CORE4-A-18 + B-12 + B-11 | typed rewrites that need the golden harness re-pointed: inhibitor/relic/heal layers go typed -> JSON -> re-validated per frame; jungler heat map uses ad-hoc JSON; TrendsController test-only twin state machine; two parsers for the same match rows; wire-mirror Serialize halves and unread fields (incl. timeline item events cached for 50 games) only for ipc roundtrip tests | core overlay/minimap_layer.rs, jungler_page.rs, trends.rs, profile_overview/sidebar.rs, profile_history/data.rs; ipc tests | ~500 L | golden harness (files unchanged, harness code changes) | 55-85
  Frage: Mehrere Stellen wandeln typisierte Daten in JSON und zurück, nur weil die Golden-Tests JSON einspeisen. Dürfen wir den Test-Rahmen (nicht die Golden-Dateien) umbauen, damit der Produktcode typisiert bleibt? Ja = ca. 500 Zeilen weniger, keine sichtbare Änderung; nur bei fehlerhaften Match-Zeilen kann "Meistgespielt" leicht anders zählen.
- **Q-RECELEM** CORE3-A-04 + B-02 + TCORE2-A-05 + B-01 | the recElem_items_v1 legacy-key migration is golden-pinned but the app never runs it | core rec_model/visibility.rs | ~25 L | golden + storage keys | 85+90
  Frage: Es gibt eine Übernahme alter Einstellungen (welche Build-Abschnitte ausgeblendet sind), die die App nie ausführt. Löschen oder einbauen? Löschen = 25 Zeilen und ein Golden-Fall weniger; einbauen = Nutzer mit sehr alten Einstellungen sehen danach Abschnitte ausgeblendet wie früher.
- **Q-SNAPSHOTS** OV2-A-07 + B-07 + TOV2-A-06 + B-10, TOV1-B-01, TOV1-B-02 | render-smoke panels::paint/PanelModel + tests/snapshot.rs + empty_panel.png; red jungle-route snapshot is byte-identical to the blue one; a blank 1920x1080 frame is pixel-compared to prove "nothing painted" | ov panels/mod.rs, tests/snapshot.rs, panel_jungle_route.rs, panel_augment_badges.rs, 3 PNGs | ~70 L + 3 PNGs (~70 KB) | frozen snapshots (removed, none changed) | 60-90
  Frage: Drei eingefrorene Snapshot-Bilder prüfen nichts Eigenes (eins ist leer, eins ist identisch mit einem anderen, eins prüft eine Funktion, die nur für diesen Test existiert). Dürfen wir sie mit ihren Tests löschen (für das leere Bild prüfen wir stattdessen, dass nichts gezeichnet wird)? Ja = 3 Bilder und ca. 70 Zeilen weniger, kein anderes Bild ändert sich.
- **Q-SCENARIOQHD** TOV2-B-11 | every preview scenario snapshotted at 1920x1080 and 2560x1440 (23 QHD PNGs, 3.4 MB) | ov tests/scenarios.rs, 23 PNGs | 3.4 MB | frozen snapshots | 40 (reviewer leans "keep")
  Frage: Jedes Vorschau-Szenario wird in zwei Auflösungen als Bild verglichen. Reicht 1920x1080? Ja = 23 Bilder (3,4 MB) weg und schnellere Tests, aber Skalierungsfehler in 1440p fallen nicht mehr auf. Empfehlung: eher behalten.
- **Q-LEGACYCSS** TOV2-A-07 + B-09 | frozen legacy-overlay.css (312 lines, deleted ui/overlay.html, Ticket 63) is only asserted against literals | ov tests/fixtures/legacy-overlay.css, tests/theme.rs | ~380 L | frozen fixture | 75+70
  Frage: Die eingefrorene Kopie des alten Overlay-CSS wird nur mit festen Texten verglichen und kann keinen Fehler der App finden. Dürfen wir die Datei löschen, wenn die Panel-Tests sie nicht mehr lesen (siehe U36)? Ja = 312 Zeilen Fixture und ca. 70 Zeilen Tests weniger.
- **Q-PET64** TCORE2-A-04 | 64-combination loop in the pet presentation test cannot fail; CORE5-B-04 says an R2 RULE protects that test | core tests/pet.rs | ~43 L | reverses R2 rule (reviewers contradict) | 85
  Frage: In Runde 2 wurde festgelegt, den 64-Kombinationen-Test des Haustiers zu behalten. Ein Prüfer sagt jetzt, er kann nie fehlschlagen. Bleibt es bei der Regel? Nein = 43 Zeilen Test weniger.

### Visible behaviour or product decisions
- **Q-MAYHEM** BE1-A-05 + CORE4-A-14 + B-18 | "no Mayhem data" is decided by matching German error-text substrings and "404"; an empty parse also counts as "no data" | be recommendations/blitz.rs, core champs_model.rs | ~10 L | visible; golden + Playwright error texts | 70+85+70
  Frage: Ob es "keine Mayhem-Daten" gibt, erkennt die App an deutschen Wörtern in Fehlermeldungen. Sollen wir ein eigenes Kennzeichen dafür einführen? Ja = robuster; wenn die Quelle ihr Format ändert, siehst du eine Fehlermeldung statt "keine Daten".
- **Q-WITHSTATUS** BE1-A-04 + B-09 + IPCWIN-B-04 + CORE3-A-09 | the withStatus:false bare catalog answer is only reached by tests; every reader still handles it ("older host" tolerance in a single exe) | be static_data.rs, inproc.rs; ipc payloads/catalog.rs; core item_status.rs; ov; app | ~115 L | seam (answer shape) | 55-85
  Frage: Der Item-Katalog kennt noch eine alte Antwortform ohne Status, die nur Tests benutzen. Dürfen wir sie überall entfernen? Ja = ca. 115 Zeilen weniger; die Befehlsform ändert sich (nur intern).
- **Q-MATCHUPS** BE1-A-01 | Lolalytics Rift builds compute, cache and ship a `matchups` list nobody reads | be lolalytics_direct.rs | ~20 L | seam (JSON key disappears) | 80
  Frage: Die Lolalytics-Builds liefern eine Gegnerliste mit, die die App nie anzeigt. Weglassen? Ja = 20 Zeilen weniger, kleinerer Cache.
- **Q-QUICKPICK** APP2-B-02 + CORE4-B-10 | quick-pick profile tiles load once at boot, never after the client connects | app champs/mod.rs | ~10 L | visible (tiles appear after connect; one extra get_profile) | 70+70
  Frage: Die Profil-Kacheln in der Schnellauswahl laden nur beim Start. Wenn du den LoL-Client erst danach startest, bleiben sie leer. Sollen sie nachladen, sobald der Client verbunden ist? Ja = Kacheln erscheinen nach dem Verbinden.
- **Q-ELDER** BE4-B-04 | backend and core disagree on Elder timing after soul (300 vs 360 s) | be jungle_objectives.rs, core overlay/timers.rs | ~10 L | visible | 80
  Frage: Backend und Overlay rechnen nach der Drachenseele mit unterschiedlichen Elder-Zeiten (300 s gegen 360 s). Welche gilt? Die andere Stelle passen wir an.
- **Q-TOOLTIP** CORE4-A-15 + B-19 | rank emblem tooltip hard-coded German "-Rangabzeichen" | core profile_overview/ranks.rs | ~2 L | visible; golden profile_overview.json | 90+90
  Frage: Der Tooltip am Rang-Abzeichen ist in allen Sprachen deutsch ("-Rangabzeichen"). Übersetzen? Ja = Tooltip in der UI-Sprache, ein Golden-Wert ändert sich.
- **Q-FAVORED** APP4-B-10 | FAVORED chip uses class state-chip--success, which no CSS defines | app style.css, core draft_board/session.rs | +3 L | visible (chip gets colour) | 85
  Frage: Der "FAVORED"-Chip im Draft soll grün sein, hat aber keine Farbe, weil die CSS-Klasse fehlt. Farbe ergänzen? Ja = Chip wird farbig, ein Screenshot ändert sich.
- **Q-TABKEYS** APP4-A-02 | tab shortcuts 1-5 exist in the web build only, not in the desktop exe | app router.rs, app.rs | ~40 L | visible | 85
  Frage: Die Tasten 1-5 zum Tab-Wechsel gibt es nur in der Web-Vorschau, nicht in der Windows-App. In die App einbauen oder auch aus der Vorschau entfernen?
- **Q-COMPAT** CORE2-A-01 + A-02 | Live tab renders a permanently hidden "compat" host; core computes items/source/meta only for it; the "live rec unavailable" text lands only there | core live_board/panel.rs, board.rs, session.rs; app live board | ~150 L | golden live_board.json | 90+85
  Frage: Der Live-Tab enthält einen immer unsichtbaren Bereich, und der Hinweis "Live-Empfehlung nicht verfügbar" landet nur dort. Löschen, oder den Hinweis sichtbar machen? Löschen = ca. 150 Zeilen weniger; sichtbar = du siehst den Hinweis.
- **Q-QUIETTICK** CORE2-B-01 | the TickStamp quiet-tick sensor almost never reports quiet (it includes the m:ss game time); pinned on purpose by unit tests | core live_board/board.rs | ~105 L | edge (one more notify on identical tick) | 75
  Frage: Ein Mechanismus soll unveränderte Live-Ticks überspringen, greift aber fast nie. Löschen (samt der Tests, die ihn absichtlich festhalten)? Ja = ca. 105 Zeilen weniger, kein sichtbarer Unterschied.
- **Q-RIOT** BE5-B-06 + B-05, (BE5-A-09) | Riot web API feature: no screen can set the key any more; backfill batch exceeds the stated rate limit and resume starts at 0 | be riot_api.rs, storage.rs; app backfill button | ~900 L | seam (commands, storage key) | 80/70
  Frage: Für die Riot-API kann man keinen Schlüssel mehr eingeben. Soll die Funktion ganz raus? Ja = ca. 900 Zeilen weniger; wer noch einen alten Schlüssel gespeichert hat, verliert den Verlaufs-Nachimport. Nein = wir reparieren Ratenlimit und Fortsetzen.
- **Q-BRIDGE** BE5-A-05 + B-04 | native overlay bridge loop runs for an off-by-default reader of a frozen renderer (D-65/70/71) | be native_overlay_bridge.rs (760), ov bridge_frame.rs, core bridge_payload, startup.rs, live_client.rs | ~450-900 L | seam (publish_native_overlay_minimap) + boundary live_client.rs | 80+75
  Frage: Die "native Overlay-Brücke" arbeitet für einen Leser, der standardmäßig aus ist und nicht mehr weiterentwickelt wird. Ganz entfernen? Ja = 450-900 Zeilen weniger, die Opt-in-Option verschwindet.
- **Q-LSIMPORT** BE5-A-06 | legacy localStorage import write branch cannot run any more | be storage.rs, inproc.rs, ipc args | ~150 L | seam (storage_initialize args) | 85
  Frage: Die Übernahme von Einstellungen aus der alten Tauri/Browser-Version kann nicht mehr laufen. Löschen? Ja = ca. 150 Zeilen weniger, Befehlsargumente werden kleiner.
- **Q-TAURIERR** BE5-B-10 | command_args reproduces Tauri error texts for a single backend | be command_args.rs, Playwright mocks | ~175 L | error texts change; contract tests | 55
  Frage: Fehlermeldungen der Befehle ahmen noch das alte Tauri-Format nach. Vereinfachen? Ja = ca. 175 Zeilen weniger, Fehlertexte lauten anders.
- **Q-OVPOS** BE2-A-14 + B-16 | OverlayPos.x_px/y_px legacy fields | be settings.rs | ~8 L | persisted settings.json loses 2 keys | 85+70
  Frage: Zwei alte Positionsfelder in settings.json werden nicht mehr gebraucht. Löschen? Ja = beim nächsten Speichern fehlen sie in der Datei, sonst keine Änderung.
- **Q-CALIBKEY** BE4-B-02 | minimapCalibration_v1 layout key built in 3 places; 4 HUD parsers | be jungle_tracker.rs, relic_vision.rs | ~85 L | storage key format (must stay byte-identical) | 70
  Frage: Der Speicherschlüssel der Minimap-Kalibrierung wird an drei Stellen gebaut. Dürfen wir das zusammenlegen (Schlüssel bleibt Byte für Byte gleich)? Ja = ca. 85 Zeilen weniger.
- **Q-JUNGLEPORT** BE4-A-05 + B-07, BE4-A-03, BE4-B-05, BE4-B-06, BE4-B-12 | jungle estimator: branches only tests reach (port fidelity); 4 MB item catalogue is a hard precondition for an optional trigger; two minimap-size formulas, neither fits the measured datum; relic thresholds and jungle constants from third-party bytecode, never validated | be jungle_estimator.rs, jungle_tracker.rs, jungle_capture.rs, relic_vision.rs, jungle_map.rs; core minimap.rs | ~120 L | core golden numbers (formula) | 35-90
  Frage: Der Jungle-Schätzer ist eine Portierung mit nie gemessenen Konstanten. Sollen wir (a) ungenutzte Zweige löschen statt der Vorlage treu zu bleiben, (b) den Tracker auch ohne den 4-MB-Item-Katalog starten und (c) mit einer Aufnahme aus einem echten Spiel die Minimap-Größe und die Schwellen nachmessen? Ja zu (a) = ca. 60 Zeilen weniger; (b) Tracker läuft öfter; (c) braucht deine Aufnahmen.
- **Q-AUGMENT** BE3-A-04 + B-03 (+A-08), BE3-A-18 + B-01, BE3-B-15, BE3-B-18, BE1-B-06 | augments: apply_rating re-validates the envelope + unreachable non-blitz branch (reverses R2 #156); Arena branch of the HTML tier parser lives only through its tests (R2 RULE kept it); failed tier refresh waits 60 s like success (a test pins that); hard-coded queue list gates the feature; Blitz tiers through 3 pipelines | be augment_selection.rs, augment_overlay.rs, augment_tiers.rs, mayhem.rs, blitz.rs | ~250 L (+ up to 1000 for the pipeline merge) | reverses R2 decisions; seam for the merge | 45-85 (reviewers split on the Arena branch: A Q 50, B delete 85)
  Frage: Bei den Augments wurden in Runde 2 zwei Dinge bewusst behalten (doppelte Prüfung, Arena-Zweig). Dürfen wir sie jetzt löschen? Soll ein fehlgeschlagenes Laden der Tier-Liste schneller als nach 60 s neu versucht werden? Soll die feste Queue-Liste durch eine Modus-Prüfung ersetzt werden? Ja = ca. 250 Zeilen weniger, schnellere Erholung nach Fehlern; neue Spielmodi bekommen Augments automatisch.
- **Q-DEADLINE** BE1-B-05 | timeout/retry/deadline mismatch; 4 commands without deadline (recorded decision D-57) | be transport.rs, resolver.rs | ~0 L | visible latency; reverses D-57 | 70
  Frage: Vier Befehle haben keine Gesamtfrist (Entscheidung D-57). Soll das so bleiben? Nein = bei hängenden Quellen erscheint früher eine Meldung.
- **Q-CHAMPLOADER** BE1-B-11 | startup champion loader duplicates the static_data download, no disk fallback | be data_dragon.rs, static_data.rs | ~100 L | visible timing, status source | 60
  Frage: Beim Start werden die Champion-Daten doppelt geladen, einmal ohne Rückgriff auf die Festplatte. Zusammenlegen? Ja = ca. 100 Zeilen weniger, App kann offline schneller starten; Status-Meldung beim Start kann sich ändern.
- **Q-ALOCALE** CORE1-A-01 + B-01 + TCORE1-B-04 | app_locale: 2,380-line port of Chromium's locale matcher, used only to break ties when choosing a TTS voice (+ tools/locale generator) | core overlay/app_locale.rs, app_locale/data.rs, tests/overlay_app_locale*, tools/locale/ | ~2380 L | tests/goldens of that module | 90+90
  Frage: Fast 2.400 Zeilen bilden Chromes Sprachauswahl nach, nur um bei mehreren passenden Sprachausgabe-Stimmen eine zu wählen. Durch eine einfache Regel ersetzen (z. B. exakte Sprache, sonst erste Stimme der Sprache)? Ja = ca. 2.380 Zeilen weniger; bei regionalen UI-Sprachen kann eine andere Stimme gewählt werden.
- **Q-TRENDSROUTE** CORE4-A-16 | trends hash deep link (route.rs) still a product feature on desktop? | core trends/route.rs, page.rs | ~370 L | visible (reload restore); golden trends_view | 50
  Frage: Die Trends-Seite merkt sich Filter in der Adresse (#...). In der Windows-App sieht man keine Adresse. Brauchst du das? Nein = ca. 370 Zeilen weniger, Filter gehen beim Neuladen verloren.
- **Q-CHARTJS** CORE4-A-17 + PW-B-10 | trends/layout.rs re-implements Chart.js box layout for pixel parity; a 208 KB Chart.js copy is kept only to compare axes with the deleted UI | core trends/layout.rs (560), tests/preview/fixtures/chart.umd.js, trends.spec.js | ~455 L + 208 KB | golden + snapshots | 40/50
  Frage: Das Trends-Diagramm rechnet das Layout von Chart.js pixelgenau nach, und für den Vergleich liegt eine 208-KB-Kopie von Chart.js im Repo. Ist Pixelgleichheit mit der alten Oberfläche noch nötig? Nein = ca. 450 Zeilen und die Kopie weg; Achsen können sich leicht verschieben.
- **Q-TRENDSGATE** CORE4-B-13 | trends answer: strict typed gate, then a lenient reader | app champs/trends/mod.rs, ipc payloads/trends.rs | ? | seam; diagnostic text | 75
  Frage: Die Trends-Antwort wird erst streng geprüft und dann trotzdem nachsichtig gelesen. Eine der beiden Prüfungen streichen? Welche, entscheidest du: streng (Fehler sichtbar) oder nachsichtig (zeigt, was geht).
- **Q-LIVEGATE** IPCWIN-A-05 + B-05 (typed-gate part) | ActiveLiveSnapshot is a strict typed tree although the product reads only inGame + items | ipc payloads.rs, app state.rs | ? | contract doc | 70+75
  Frage: Die Live-Daten werden komplett streng geprüft, obwohl die App nur zwei Felder braucht; jede Formatänderung von Riot bricht alles. Nur die benötigten Felder prüfen? Ja = robuster bei Riot-Änderungen, Vertrag wird lockerer.
- **Q-PETSTORE** APP4-A-07 + B-04 | two pet store adapters; Playwright drives the web one, which never ships | app pet.rs, settings/hook.rs, pet specs | ~120 L | spec rework | 60+70
  Frage: Die Playwright-Tests des Haustiers prüfen einen Speicherweg, den nur die Web-Vorschau hat. Auf den echten Weg umstellen und den Web-Weg löschen? Ja = ca. 120 Zeilen weniger, Tests prüfen das, was du auslieferst.
- **Q-PREVIEWHOOK** APP1-A-01 + B-07 | wasm preview hook profileBackgroundUrl + one Playwright spec case, double-pinned | app profile/web_hooks.rs, profile spec | ~68 L | Playwright spec | 75+90
  Frage: Ein Vorschau-Hook und ein Playwright-Fall prüfen dasselbe zweimal. Beide löschen? Ja = ca. 68 Zeilen weniger.
- **Q-GAMEIMG** APP2-B-04 | GameImg duplicates FallbackImg (R2 rejected merging) | app champs/mod.rs + 5 callers | ~75 L | edge; reverses R2 | 65
  Frage: In Runde 2 wurde abgelehnt, die beiden Bild-Komponenten zusammenzulegen. Neu überdenken? Ja = ca. 75 Zeilen weniger, bei fehlenden Bildern kann der Platzhalter minimal anders aussehen.
- **Q-COLLATION** APP2-B-05 | WebView name-collation machinery for champion names | app champs/name_order.rs, champs/mod.rs | ~150 L | visible for some locales | 75
  Frage: Champion-Namen werden mit einer eigenen Sortiermaschine über die WebView sortiert. Reicht einfache Sortierung? Ja = ca. 150 Zeilen weniger; in manchen Sprachen ändert sich die Reihenfolge leicht.
- **Q-ABOUTURL** APP3-A-09 | About card links the old repo URL and relies on a redirect | app settings/app.rs | ~0 L | visible (link target) | 80
  Frage: Der Link im "Über"-Bereich zeigt auf die alte Repo-Adresse. Auf die neue ändern? Ja = Link geht direkt zum Ziel.
- **Q-CSP** APP4-A-11 | CSP connect-src keeps Tauri-era sources | app desktop/index.rs, tests/desktop_shell.rs | ~0 L | maybe visible; test pins the CSP | 55
  Frage: Die Sicherheitsrichtlinie der App erlaubt noch Verbindungen aus der Tauri-Zeit. Streichen (nach Test auf Windows)? Ja = strengere Richtlinie, ein Test wird angepasst.
- **Q-DEBUGPORT** APP4-A-13 | release exe accepts --remote-debugging-port | app desktop/host.rs, verify.yml | ~5 L | flag stops working in release | 60
  Frage: Die ausgelieferte exe akzeptiert einen Debug-Port, über den andere Programme die Oberfläche steuern können. Nur in Test-Builds erlauben? Ja = sicherer; der CI-Smoke-Test nutzt dann einen Test-Build.
- **Q-BUNDLE** APP4-B-13 | Dioxus.toml [bundle]/NSIS + icon.icns unused | app Dioxus.toml, icons/ | ~20 L + 2 files | none | 70
  Frage: Installer-Einstellungen (NSIS) und ein macOS-Icon werden nicht benutzt. Löschen? Ja = 20 Zeilen und 2 Dateien weniger.
- **Q-PREVIEW** OV1-A-12 + OV2-A-08 + B-11 | the overlay --preview player ships in the release exe, with the build machine's source path compiled in as default fixtures path | ov cli.rs, preview.rs | ~80 L | CLI surface | 40/60/75
  Frage: Die Overlay-exe enthält einen Vorschau-Modus mit einem Pfad von deinem Build-Rechner. Nur in Test-Builds behalten? Ja = kleinere exe, kein fremder Pfad darin; `--preview` in der ausgelieferten exe entfällt.
- **Q-OVCATALOG** OV1-B-12 | overlay runs a second JS-shaped catalogue loader; host could push it instead | ov catalog.rs (~700 + 2000 test) | ~700 L | additive seam | 50
  Frage: Das Overlay lädt den Item-Katalog selbst nach, statt ihn von der App zu bekommen. Umbauen? Ja = langfristig ca. 700 Zeilen weniger, aber ein neuer Befehl zwischen App und Overlay. Großer Umbau.
- **Q-OVSECRETS** OV1-B-13 | the overlay process keeps every app setting including API keys | ov backend_pipe.rs, store.rs | ~20 L | none if allow-list complete | 55
  Frage: Der Overlay-Prozess bekommt alle Einstellungen, auch API-Schlüssel. Nur die nötigen Einstellungen schicken? Ja = Schlüssel bleiben im Hauptprozess.
- **Q-RING** OV2-A-03 + B-05 | route ring repaints the whole overlay at 60 Hz (jungler page capped at 30 Hz) | ov jungle_route.rs, app.rs, tests pin RING_FRAME | ~1 L | visible (ring 30 fps) | 65+75
  Frage: Der Ring der Jungle-Route zeichnet das ganze Overlay 60-mal pro Sekunde neu. Auf 30 senken? Ja = weniger Last im Spiel, Animation etwas weniger flüssig.
- **Q-FONTS** OV2-B-01 | two system-font fallbacks are active (eframe system_fonts provider + hand-written Hangul loader) | ov Cargo.toml, theme.rs, system_fonts.rs, cli.rs | ~630 L | maybe snapshots | 90
  Frage: Das Overlay sucht Ersatzschriften auf zwei Wegen. Einen streichen? Welchen, hängt davon ab, ob koreanische/asiatische Namen auf deinem Rechner mit beiden Wegen korrekt erscheinen; Ja = bis zu 630 Zeilen weniger.

### Tooling, CI, Linux
- **Q-RELEASEPROFILE** TOOLING-A-01 + B-01 | the root [profile.release] never reaches the shipped exe (companion-app is its own workspace) | Cargo.toml (root), crates/companion-app/Cargo.toml | ~5 L | (b) changes the shipped binary | 95+90
  Frage: Die Optimierungs-Einstellungen für Release-Builds im Haupt-Cargo.toml wirken auf die ausgelieferte exe gar nicht. Löschen oder in die App übernehmen? Übernehmen = exe wird kleiner/anders optimiert (testen); Löschen = nichts ändert sich.
- **Q-LOCKFILES** TOOLING-B-02 | two lockfiles; 147 of 501 shared crates have different versions, so tests run on a different dependency graph than the exe (R1 C-43 deferred this) | Cargo.toml, crates/companion-app, two Cargo.lock | ? | dependency versions move once | 80
  Frage: Getestet wird mit anderen Bibliotheksversionen als ausgeliefert (147 Unterschiede). Sollen wir die App in den Haupt-Workspace holen (in Runde 1 verschoben)? Ja = Tests prüfen genau die ausgelieferten Versionen; einmalig ändern sich viele Versionen.
- **Q-LINUXCI** TOOLING-B-03 + TOOLING-B-13 | the Linux CI job cannot pass at HEAD (scoreboard_probe uses a cfg(windows) module) and gates nothing; deny.toml audits non-shipping Linux/BSD targets (5 ignores) | verify.yml linux-core, gates.sh, kittest [linux], deny.toml | ~60 L + 45 min CI | none | 90/65
  Frage: Du hast gesagt, Linux ist nicht wichtig. Den Linux-CI-Job (der zur Zeit sowieso fehlschlägt) und die Linux-Prüfungen in deny.toml streichen? Ja = 45 Minuten CI weniger und 5 Ausnahmen weniger; Linux-Builds werden nicht mehr geprüft.
- **Q-SHELLSMOKE** TOOLING-A-11 | the "Shell smoke with debugging port" CI step is covered by the CDP smoke after it (Ticket 09 requirement) | verify.yml | ~6 L | loses the --smoke + port exit-0 check | 55
  Frage: Ein CI-Schritt aus Ticket 09 prüft dasselbe wie der nächste Schritt. Streichen? Ja = schnellere CI, die Ticket-Anforderung gilt dann als vom zweiten Schritt abgedeckt.
- **Q-PROBEFIXTURE** TOOLING-A-12 + B-16 | tools/augment-probe/fixtures-2026-09-23.json has no reader; README cites a deleted twin | tools/augment-probe/, README.md | ~48 L + dir | none | 85+90
  Frage: Eine Aufnahme-Datei unter tools/augment-probe wird von nichts gelesen. Brauchst du sie als Archiv? Nein = Datei weg, README korrigiert.
- **Q-PWWORKERS** PW-B-08 | Playwright runs with workers=1 because of the opt-in Helium browser; parallel Chromium would cut 8-15 min | playwright.config.js | ~2 L | gate time | 55
  Frage: Die Playwright-Tests laufen nacheinander wegen des Helium-Browsers. Mit Chromium parallel laufen lassen? Ja = 8-15 Minuten schneller; Helium nur noch auf Wunsch.

## Bucket 4: skip (for now)

ids | title | confidence | why skipped. Mostly unmeasured performance work, low confidence, or a contradiction between reviewers.

- APP1-A-07 + B-01 | LiveHost read-only access through the write guard wakes subscribers | 45/85 | reviewers contradict on the worth
- APP1-B-03 + CORE4-B-09 | ProfilePayload held twice + deep clones on render (Rc props) | 75/70 | ~15 sites, edge on identical re-delivery, no measured cost
- APP1-B-06 | single history signal for everything | 75 | no measured cost, low-med risk
- APP1-B-09 | ward emblem O(W^2) | 70 | W is tiny
- APP1-B-10 | CollectionPage second run | 55 | low confidence
- APP1-B-11 | ShapeNode component per SVG element | 70 | may touch SSR output
- APP1-B-12 + CORE4-B-15 | seed_rank_history takes typed ranks as JSON | 60+60 | 12 golden cases pass Value; harness churn for ~6 lines
- APP2-A-02 + APP4-B-02 | components and theme read lang/mode off the whole-store signal (4 evals per store write) | 65/75 | edge: pro-row ages stop refreshing; wide change. A theme.rs-only memo could be revisited.
- APP3-A-01 + B-11 | live tick 1 Hz re-renders the hidden Settings tab; aging texts silently depend on it | 75/60 | hidden coupling, edge (age texts freeze without an explicit clock); B frames it as an owner question
- APP3-B-08 | Inputs::of clones rec/syn JSON | 65 | med risk, no measurement
- APP3-B-10 | StaticData dirty-flag cache + duplicate catalogs | 55 | med risk
- APP3-B-12 | BoardView built 3x per tick | 60 | overlaps CORE3-B-04 (B2), do that first
- APP4-A-08 + B-14 (tr part) | delete the tr helper (216 call sites, 59 files) | A delete / B keep | reviewers contradict; pure churn
- BE1-A-02 + B-03 | item evidence docs in a process global; store per locale | 60+70 | changes the cache disk layout
- BE1-A-03 | get_item_db re-reads the item table each call | 50 | low confidence
- BE1-B-02 | one op.gg lane doc, 3 download paths/caches | 70 | med risk, unclear saving
- BE1-B-07 | MayhemTiers own detached-write engine | 55 | low confidence
- BE1-B-08 | DDragon versions.json fetched in 4 places with 4 cache policies | 60 | changes freshness 1h -> 6h
- BE1-B-10 | RecCache serializes the whole map under the lock | 55 | unmeasured
- BE2-A-15 (phase GET part) | extra gameflow phase GET | 70 | boundary + edge timing
- BE2-B-04 | loading screen: gameflow fetched 3 ways, one loop never ends | 60 | med risk, timing
- BE2-B-09 | draft/gameflow session cloned every champ-select event | 65 | boundary-adjacent, unmeasured
- BE2-B-13 | loading window resynced ~9x/s from two loops | 50 | boundary, low confidence
- BE2-B-14 | one 2 s timeout for loopback and Riot-proxied LCU | 45 | speculative
- BE3-A-13 | ActionKind variants + no-op override test-only | 50 | low confidence
- BE3-A-14 | slots_complete restates len()==3 + its test | 62 | tiny
- BE3-A-15 | fixture key mayhemMetadata unread | 70 | ticket T2.7 says fixture keys are fixed
- BE3-A-16 + B-14 | find_game requires exact title + install folder name | 45+50 | observation only (D-55)
- BE3-A-17 | provider code bends to tests (schema escape) | 55 | low confidence
- BE3-B-13 | card geometry calibrated on 16:9 only | 60 | needs recordings
- BE3-B-16 | 4 Hz capture for the whole match, cost never measured | 70 | measure first
- BE3-B-17 | tier refresh every 60 s re-clones envelopes | 60 | unmeasured
- BE3-B-19 | two augment catalogs from two hosts | 45 | low confidence
- BE4-B-10 | jungle on_live resets the tracker every second in a settled state | 60 | edge on generation, med risk
- BE4-B-11 | HUD-circle download: rename table + HTML scrape | 65 | no change proposed
- BE4-B-13 | two 1 s throttles in series; sighting alert never cleared | 55 | cadence edge
- BE5-B-08 | publish sink fallible though it cannot fail | 65 | touches lcu_client.rs tests for ~15 lines
- BE5-B-11 | needs_damage_backfill deep-syncs forever without damage | 35 | low confidence
- BE5-B-12 | two producers build the same history row/detail | 40 | med-high risk, seam
- BE5-B-13 | every event wakes 3 subscribers, copied twice | 60 | unmeasured
- CORE1-A-08 + B-10 | jungle_route::view rebuilt every 60 Hz frame | 70+60 | memo key completeness risk
- CORE1-A-09 + B-05 (part 2) | inhibitor layer deserializes events per frame | 85+90 | part 1 (early return) is in U21; part 2 is wider
- CORE1-B-12 | two minor per-call recomputations | 70 | negligible
- CORE2-A-11 (full) | merge preview.rs icon builder into assets_url | 55 | const part is in U22
- CORE2-B-04 | stored JSON parsed repeatedly in one tick | 85/60 | must keep corrupt-liveHidden removal timing
- CORE3-B-04 (equality-guard part) | skip identical BoardView | 60 | accessor part in U24
- CORE3-B-08 | BoardLabels: 20 strings cloned into 6 components | 70 | 7 app files + golden test code
- CORE5-A-11 | i18n dictionary parsed into a Value tree + leaked second copy | 55 | low confidence
- CORE5-B-09 | champ_id normalizes the whole champion table per call | 50 | low confidence
- IPCWIN-B-07 | host writes to the overlay without deadline; unbounded event queue | 55 | visible restart behaviour, med risk
- OV1-A-03 | GateInput hold key + clone of all held keys | 65 | med risk
- OV1-A-07 + B-03 | panel models + timeline rebuilt on every store revision | 50+55 | memo key risk
- OV1-A-08 | UI language String -> Lang per frame | 55 | low value
- OV1-A-10 | test-only probes maintained every production frame | 50 | needs a test redesign
- OV1-A-11 | CatalogSync::load classifies results for tests only | 45 | low confidence
- OV1-B-02 | pipe loop Windows-only; Linux tests run a hand copy | 65 | owner: Linux not important
- OV1-B-04 | Retained deep-compares/clones 4 panel models per frame | 60 | unmeasured
- OV2-A-05 | Hangul fallback loaded for every language | 50 | depends on Q-FONTS
- OV2-B-04 | plate panels build the layout plan twice per frame | 80 | wide change, snapshots are the only check
- PW-B-07 (b) | mount gate fixed 150 ms per page load | 50 | part (a) in U42
- PW-B-09 | /ui/pet.js route seam replaceable by a boot seed | 50 | overlaps Q-PETSTORE
- TAPPBE-A-05 + B-11 | item_freshness router + text_of tests test only fakes | 70+55 | pin only indirect (fails the strict test rule)
- TAPPBE-A-10 + B-08 | item_freshness oracle waits on 100/300 ms wall-clock guesses | 40+65 | low confidence
- TAPPBE-B-13 | warm_fallback 600 ms real wait | 50 | paused clock risk
- TCORE1-A-07 + B-07 | 6.9 MB PNG fixtures decoded at opt-level 0 | 50+50 | unmeasured
- TOV1-A-10 | "saved beyond top-left" shell tests repeat layout.rs clamp tests | 60 | top-inset case may not be covered
- TOV2-B-04 | share one wgpu device across rendering harnesses | 50 | lavapipe crash note in CI, snapshots indirectly
- TOV2-B-07 (paused-clock part) | run hydration tests with start_paused | 50 | ClientSession may do real I/O
