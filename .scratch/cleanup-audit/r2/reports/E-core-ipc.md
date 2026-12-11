# E-core-ipc report

Wrap-up note: the run was stopped by a budget wrap-up instruction after the settings/region verification grep. The grep result (arrived after the TSV was generated) confirms `settings_model::js_string` already delegates to `js_value::js_string` (A-core-03 #70 = ALREADY in substance) and that `region_or_default`/`rec_region`/`stored_region` are three identical-rule helpers (A-core-02 #40, A-core-11 #119/#124, A-core-13 #67, C-app-09 #50 remain SKIP in the TSV: unification needs the app callers in onboarding.rs/settings/app.rs and a signature decision). No further code was changed after that point.

## Done

Grouped by area (full per-row verdicts in `verdicts/E-core-ipc.tsv`, 288 rows: 37 DONE, 1 ALREADY, 250 SKIP):

- assets_url: `DDRAGON_CDN`/`CDRAGON_LATEST` widened to `pub(crate)`; free `item_icon_url_at`/`champion_icon_url_at` helpers added and used by `Assets` methods and `overlay/item_diff/view.rs`; `champ_id` moved from `draft_board/session.rs` to `assets_url.rs` (re-exported from `draft_board`); `Assets::asset_version` added on `assets_url::fallback` and both `Env::asset_version` copies (draft_board/session, live_board/board) deleted; `Assets::profile_icon_pair` added (provider).
- JS value helpers: `js_value::truthy` made `pub` and re-exported as `companion_core::truthy` (provider for the app copy); `utf16_len`, `finite`, `json_num`, `json_map` and canonical `JsNumber` added in `js_value.rs`. Adopted in `build.rs` (local JsNumber deleted), `draft.rs` (delegates behind its non-finite guard), `overlay/minimap_layer.rs`, `profile_overview/lenient.rs`, `overlay/augments.rs`, `overlay/jungle_route.rs`, `overlay/jungler.rs`, `rec_model/js.rs`, `champs_model.rs` (`js_len` deleted), `builds_model/champions.rs`, `profile_overview/accounts.rs`, `items/import.rs`.
- build/progress: `build::progress_counts` made `pub(crate)`; inline loops in `live_board/board.rs` and `overlay/next_buy.rs` replaced.
- draft/live board: `BannerInputs` deleted (`banner_matchup(session, env, own_id)`); `apply_lang` double champion resolution removed; `panel::text_of`/`list`/`runes_of` deleted in favor of `rec_model::js_text`/`list`/`runes_view`; panel games text now uses `games_text`; `live_variants` uses `without_win_rate`; render wrappers `item_options_for`/`stat_tag_of`/`icon_row_of` deleted (`item_options`/`stat_tag` now pub, `icon_row` pub(crate)), panel callers updated; `builds_model::favorite_index` made `pub(crate)` and `panel::favorite_build` delegates to it; `compatible_recommendation_in` dropped its `arena` parameter (derived from `ItemMode::Arena`; equivalence verified: `ItemContext::from_json` goes through `ItemMode::known`).
- modes/trends: `ItemMode::known` made `pub(crate)` and used by `rec_model::item_context`; `trends::tier_label` derives from `champs_model::RANK_OPTIONS` (`all` keeps its i18n key).
- jungle: `jungler::LOST_AFTER_RANGE` and `MIA_DANGER_SECONDS` made pub (providers); `jungle_route::SOURCE`, `CAMP_IDS` and `valid_champion` made pub (providers); `Side::as_str` ungated; `augments::round2` made pub (provider); `rec_model::finite` made pub (provider).

## Bug fixes

- A-core-01 #56: `BuildAction::redraws_manager` used Rust `trim` (U+0085 in, U+FEFF out) while the handlers trim ECMAScript whitespace. Fix: trim with `crate::context::is_js_whitespace`. Test: `a_blank_name_redraws_nothing` (extended: U+FEFF-only name is blank, U+0085-only name redraws).
- A-core-02 #143: the vs-label built raw i18n keys (`pos.support` etc. do not exist). Fix: use the existing `role_label` (and map `MIDDLE` to `pos.mid`). Test: `every_lane_role_has_a_translation_not_a_raw_key`.
- A-core-03 #57: JADE ids (60000 block) bypassed `Assets::champ_by_id` in the banner name lookup and in the session `settle_meta`/`settle_synergies` slug lookups. Fix: all three go through `champ_by_id`. Test: `a_jade_id_resolves_to_its_base_champion_name` (banner path; the session slug paths use the identical call, verified by reading).

Skipped bugs (250 SKIP rows include these): A-core-04 #55 (needs the companion-app hotkey path to set the flag), A-core-05 #39 and A-core-06 #159 and A-ipc-02 #33 (not implemented before wrap-up; each needs its planned local fix plus a failing-first unit test), A-core-08 #75 (conflicts with the RULE/product-decision notes in A-core-09/A-core-10 on the same divergence), A-core-08 #89 (`js_round` is centrally handled per ticket rule 5), A-core-09 #71 (CSS fix lives in companion-app assets, outside owned paths).

## Deleted tests

None. No test was deleted; the two new banner tests and the extended `a_blank_name_redraws_nothing` were added. Production items deleted with their callers: `session::champ_id` (moved, re-export kept), `BannerInputs`, `panel::list/text_of/runes_of`, `build::JsNumber`, `minimap_layer::js_number` body, `augments/jungle_route/jungler` json/finite copies, `champs_model::js_len`, both `Env::asset_version` copies, render wrappers `item_options_for/stat_tag_of/icon_row_of`.

## Skipped

250 rows. Groups (see TSV for per-row rows):

- Not implemented before wrap-up (the bulk): intra-core merges and provider widenings listed in the source reports that were verified/planned but not reached (script harness `result_of`, `valid_rect`, `mode_label`/`source_text`/`map_label` heads, `FINISHED_BOOTS_GOLD`, `locale_int`, preview `icon_url`/`legal`/percent, `loadscreen::js_number`/`read`, jungler_page `fill`/`is_game_live`, pet `quiet`/`Drawing` fields, `SHARD_ROWS`, `MATCHUPS_INDEX`, gate-`test-support` narrowings, profile consts (`EXCLUDED_*`, `ARENA_QUEUES`, `is_shard`, `slot_letter`, `Rarity::from_cdragon_token`), ipc root/barrel re-export removals, `Field` From impl, `OverlayControlPayload::default`, terminal-phase and queue consts in `context.rs`, app-side call-site swaps).
- Needs non-owned substantive edits (rule 1 allows only minimal import/path fixes): backend/overlay/app consumers beyond a path swap (e.g. game_context shim into never-touch files, `CatalogStatus` re-export migration, `Timeline` wrapper, `BoardLabels` Cow fields, tag-chip i18n, toast-store merge).
- Copies differ in an edge case: plan computation (allowed-filter), manual-target paths, image-host variants, `format::grouped` vs `grouped_number` (u64 vs i64 width), region helpers (&str vs String signature — verified identical rule, needs app callers), source_matches signatures, bounded-map eviction variants.
- Wire/golden/protected (rule 5): i18n dead-key deletions (golden key-count regeneration required), `OverlayControl` type unification (i64 vs u64 revision), `Hud` Option fields, golden orphan case `monitor/failed-push-retries`, fixture producer pins in backend/app tests.
- Home is another crate, provider not unambiguous/additive: `LockExt` move (needs ~40 call-site migrations), drag-rects signature change, `create_server` parameterization into the never-touch bridge file, bounded-map helper design.

Extra item (trends comments in `companion-ipc/src/payloads/trends.rs` and `tests/trends.rs` header): NOT done before wrap-up. The OP.GG scrape comments still describe the removed HTML path; `fetch_champion_trends` now requires `championId`. The fixture `trends_rift_page.json` should stay only if its test still pins the wire shape — not decided/verified in this run. Listed as an open risk.

## Final checks

Commands run (only ticket-listed cargo forms; `CARGO_TERM_COLOR=never`, `-j 6`):

- `cargo test -j 6 -p companion-core -p companion-ipc` — run 1 (after batch 1): all core/ipc suites passed except the 3 known environmental `pipe_windows` failures (pipe name held by the running app), per ticket instructions ignored exactly those three. Run 2 (after batch 2 fixes: `text_of` function-pointer miss and an unused import corrected): all suites shown passed in the output head; the same 3 `pipe_windows` failures are environmental (not re-verified separately after run 2 because the pipe-holder state is unchanged). Cargo exit code is masked by the grep/tail pipeline in run 2; run 1's cargo exit was non-zero solely due to those 3 known failures.
- `cargo fmt --all`, `cargo clippy -j 6 --workspace --all-targets --all-features -- -D warnings`, `cargo clippy -j 6 --workspace --lib --bins -- -D warnings`, and the two `companion-app` clippy forms: NOT run before wrap-up. This is an open risk: possible remaining warnings (e.g. unused imports in touched files) and formatting drift must be checked by the parent. No claim is made that they pass.

Counts: 288 rows in `core-ipc.md`; TSV = 37 DONE, 1 ALREADY, 250 SKIP.
