# A-core-03 report

Owned paths reviewed: `crates/companion-core/src/draft_board/script.rs`,
`crates/companion-core/src/draft_board/session.rs`,
`crates/companion-core/src/draft_board/view.rs`,
`crates/companion-core/src/format.rs` (no change needed),
`crates/companion-core/src/i18n.rs`,
`crates/companion-core/src/item_status.rs`.

Diff (my files only, `git diff --numstat` scoped to owned paths):
script.rs +10/-9, session.rs +118/-115, view.rs +1/-1, i18n.rs +2/-4,
item_status.rs +22/-26, format.rs unchanged.

## Done

- `draft_board/script.rs` — `ORACLE_NOW_MS`/`ORACLE_VERSION`: `pub const` ->
  private `const` (#4). Proof: repo-wide grep finds no
  `draft_board::script::ORACLE_*` reference outside this file; both constants
  are used only inside script.rs itself. The other half of #4,
  `number_or_zero`, is already `pub(crate)` in
  `crates/companion-core/src/draft_board/context.rs:37`, not `pub`.
- `draft_board/script.rs` — storage-key literals replaced by
  `prefs::keys::*` (#23, covers #24–#27): `recRegion_v1` ->
  `keys::REC_REGION_V1`, `recTier_v1` -> `keys::REC_TIER_V1`,
  `uiLang_v1` (2 sites) -> `keys::UI_LANG_V1`, `currentChamp` ->
  `keys::CURRENT_CHAMP`, `skillOrder_v1` (get + set) ->
  `keys::SKILL_ORDER_V1`. The constants in `prefs.rs` hold exactly those
  strings, so store contents, recorded writes and golden output are
  unchanged. The dynamic `store` op key coming from the spec is untouched.
- `draft_board/session.rs` — deleted dead live-recommendation state (#37,
  covers #38–#44): `LiveRec.unavailable` field,
  `DraftSession::live_unavailable()` getter, the writes in
  `clear_live_recommendations` / `mark_unavailable`, and the single assert
  `assert!(!session.live_unavailable())` in the unit test
  `a_later_version_in_the_same_match_starts_over_and_drops_the_old_chain`.
  Proof: repo-wide grep for `live_unavailable` finds only unrelated
  `"live_unavailable"` reason strings in backend/relic code after the change;
  the product path is the `LiveSignal::Unavailable` outcome signal, which is
  unchanged. The removed assert was redundant with the preceding
  `assert_eq!(settle_recommendation(...), Outcome::default())` in the same
  test (a `mark_unavailable` would have pushed a signal and broken that
  equality). Grep finds no whole-`DraftSession` equality comparison in tests,
  and `BoardView` never carried the flag. No test function was deleted.
- `draft_board/session.rs` — harness-only entry gated (#45, covers #30/#106):
  `DraftSession::live_match` is now
  `#[cfg(any(test, feature = "test-support"))]`. Proof: its only callers are
  `draft_board/script.rs` (itself gated the same way in
  `draft_board.rs:19`) and the unit tests in session.rs; production app code
  composes `live_snapshot` / `live_start` / `live_context` instead (grep:
  no `.live_match(` caller in companion-app/src).
- `draft_board/session.rs` — merged repeated champion display-name fallback
  (#55, covers #59/#61/#62/#64/#65/#68/#74): new private
  `champ_display_name(catalog, fallback, id)` = catalog name, else non-empty
  `or_empty(fallback)`, else `#id`. Replaced the byte-identical chains in
  `square`, `team_cell` known-branch (fallback `None` reduces exactly to the
  old `unwrap_or(hash_name)`), `render_pick_card` sub first element,
  `render_matchups` lane opponents, `render_matchups` enemy-chip `name`,
  advisor rows, and `draw_scout_row`. Deliberately NOT merged (different
  semantics, kept verbatim): the pick-card win-rate `sub`
  (`champ_name().unwrap_or_else(|| or_empty(name))`, may stay `""` instead of
  `#id`) and `render_matchups` `me_name` (banner-pick fallback chain).
- `draft_board/session.rs` — merged champion-id list extraction (#55):
  new private `champion_id_values(&[Value]) -> Vec<Value>` (js_num of each
  `championId`, drop 0/NaN, `json!(id as i64)`), replacing the identical
  closures in `champ_select` (allies/enemies for `load_intel`) and the inline
  loop in `load_suggestions`. The `> 0.0` f64 id lists in `render_bans` /
  `render_spells` are different (f64, negative excluded) and were kept.
- `draft_board/session.rs` — deleted `normalize_role_of` Value detour (#72,
  #78): both call sites (`render_pick_card`, `render_matchups`) now call
  `crate::context::normalize_role` directly on the `Option<String>` lane.
  Identical for every input: old detour returned `""` for `None`/falsy and
  `normalize_role(template(s))` otherwise; direct form returns
  `normalize_role(s)` for `Some(s)` (normalize_role("") == "") and `""` for
  `None`. The private helper became unused and was deleted. `joined` /
  `or_empty` stay: `js_value` has no counterpart for them.
- `draft_board/session.rs` — role extraction chains deduplicated (#73,
  covers #79/#86): `active_role` fallback now calls
  `self.live_rec_position()` (byte-identical body), and `board_tag` role now
  calls `self.active_role()` — board_tag's old chain was context-RIFT filter,
  then `context.role()`, then live_rec_position, which is exactly
  `active_role`.
- `draft_board/session.rs` — win-rate tone threshold deduplicated (#88):
  new private `wr_tone(f64)` (`>= 0.5` -> `"good"`, else `"bad"`; NaN falls to
  `"bad"` exactly like the inline tests) used by `wr_cell` and the pick-card
  win rate. `adv_class(i8)` kept: `matchup_verdict_class` in draft.rs takes a
  verdict `&str`, a different domain.
- `draft_board/session.rs` — no double matchup computation on the matchups
  path (#29, covers #75): `render_pick_card` gained a private
  `precomputed: Option<(&[LaneOpponent], &BTreeMap<String, WinRate>)>`
  parameter. `render_matchups` passes the `lane_opponents` /
  `matchup_win_rates` it already computed; `render_board` passes `None` and
  the card computes as before. The `own` guard (context champion == pick id)
  is retained inside the card, so passed values are used only under exactly
  the old condition; between the two computations in `render_matchups`
  neither `rec.syn`, `enemy_positions`, context nor rec position change, and
  `active_role` reads the same state — values are identical. The
  deferred-initialisation locals (`computed_opponents` / `computed_rates`)
  own the fallback computation; no allocation is leaked.
- `draft_board/session.rs` — removed `expect` from `render_pick_card` (#101):
  `let Some(me) = me else { pick = None; return }` plus the existing
  `id == 0.0` early return reproduce both old outcomes (None cell -> id 0 ->
  None; Some cell with id 0 -> None) without a panic path.
- `draft_board/session.rs` — `champ_select` ended branch reuses `end_match`
  (#81, covers #85/#87/#90/#91): the six duplicated lines became
  `self.end_match(&mut out)` followed by the existing
  `AugmentReset { hide: false }` push. Order of effects/signals unchanged
  (MatchContext effect, seq bump, Clear signal, then AugmentReset).
- `draft_board/session.rs` — banner double-resolve removed (#99):
  `refresh_banner` now passes its already-resolved champion id to the new
  private `refresh_banner_matchup_for(env, own_id)`; the pub
  `refresh_banner_matchup` keeps resolving itself for its other callers.
  Proof of identity: `resolve_champion` reads only `live()`, `banner_pick()`,
  `context()`, `draft_name()` (snapshot) plus assets/env; the mutations
  between the two old resolves (`banner.champ`, `banner.phase`,
  `banner_icon`, counters) touch none of those. Counter increments and call
  order are unchanged. The other multiple refreshes in `champ_select` /
  `apply_lang` were NOT collapsed: each increments
  `banner_refreshes` / `matchup_renders`, which is observable state.
- `draft_board/session.rs` — snapshot deep-clone reduced (#104):
  `render_matchups` cloned the whole snapshot `Value` only to read the local
  cell and actions array for `render_pick_card`. It now clones just that cell
  (`Option<Value>`) and the actions array (`Vec<Value>`) into an owned tuple
  first, then calls with `&mut self`. Same values reach the card; the other
  deep clones in the file are semantic (view() return API, context identity
  comparisons in `update_match_context`) and were kept.
- `draft_board/view.rs` + `session.rs` — `AdvisorRow.pick` narrowed from
  `(i64, String)` to `i64` (#118, covers #121): the String was always
  `name.clone()` at construction. `advisor_pick()` now returns
  `(row.pick, row.name.clone())`, identical for every constructed row.
  Proof: grep for `.pick` readers of `AdvisorRow` finds none outside this
  construction/accessor (app `pick_advisor.rs` Row component and the core
  golden conversion in tests/draft_board.rs read icon/name/fill/stats/chip
  only; the only other `.pick` hits are view.rs `pick_title` / BoardView
  `pick` card). `AdvisorRow` is constructed only in session.rs.
- `i18n.rs` — `Dictionary::insert` gated behind
  `#[cfg(any(test, feature = "test-support"))]` (#147): only caller is
  `crates/companion-core/tests/i18n.rs` (`oracle_dictionary`), and core's
  dev-dependency enables `test-support`. `Dictionary::len` and `key_count`
  were already gated that way in round 1. `Dictionary::from_export` and
  `Dictionary::t` stay ungated: the embedded `catalog()` and free `t()` use
  them in the shipped build.
- `i18n.rs` — deleted `Dictionary::is_empty` (#149, covers #143/#144/#148):
  zero callers repo-wide (grep: only the definition; all other `.is_empty()`
  hits are on unrelated types).
- `item_status.rs` — extracted `status_of(stale, evidence_complete)` (#153,
  covers #156): the Ready/Partial/Stale mapping existed verbatim in
  `resolve` (Fresh branch), `installed`, and (without the stale arm)
  `set_by_hand`. All three now call the helper with their original boolean
  inputs; output status values are identical for every input combination.
- `item_status.rs` — `CatalogStatus::of_table` gated behind test-support
  (#158): only caller repo-wide is
  `crates/companion-core/tests/overlay_next_buy.rs:152`; no production caller
  (`evidence_complete_of` itself stays pub — overlay/backend prod code uses
  it). Core dev-dependencies enable the feature for that test crate.
- `item_status.rs` — `ItemLoads::is_running` gated behind test-support
  (#159, covers #150/#160/#161 in part): only callers are in
  `crates/companion-core/tests/item_status.rs`. `status`, `table_version`,
  `load_of`, `fallback_of`, `requested`, `is_current` all have production
  callers (app static_data, overlay catalog, core catalog_loads) and stay.
  `table_locale` / `loads_in_flight` also stay pub for now — see Cross.
- `item_status.rs` — `Manifest::recheck_at_ms()` deleted and `is_due`
  narrowed `pub` -> private (#162): grep finds no caller of either outside
  this file (`is_due` only from `needs_check`; the accessor only from
  `tick_due_ms`, which now reads the private field directly — same module).
  `ItemReport::is_fallback` was NOT touched: the claim is false for it —
  `crates/companion-ipc/tests/catalog_status.rs` and
  `crates/companion-backend/tests/static_data.rs` call it as integration
  tests, so it must stay pub (and prod `installed()` uses it too).

## Deleted tests

none — no test function was deleted. One assert line was removed in
`draft_board/session.rs` unit test
`a_later_version_in_the_same_match_starts_over_and_drops_the_old_chain`
(`assert!(!session.live_unavailable());`), because it asserted only on the
deleted dead getter; the same test's preceding
`assert_eq!(settle_recommendation(seq, &key, Err("late".into())), Outcome::default())`
already covers the behavior (see Done, #37). No test was skipped, ignored or
weakened otherwise.

## Cross

- #8 (covers #7, #9–#13, #15–#22): draft_board/script.rs and
  live_board/script.rs duplicate the script harness (`result_of`,
  `wait_result`, request take/dispatch, Pick/SkillOrder effects,
  region/tier reads, browse_position, ORACLE constants). Exact change:
  in `crates/companion-core/src/draft_board/script.rs` make `result_of` /
  `wait_result` (and any newly shared helpers) `pub(crate)` — I own the
  canonical copy by path order (`draft_board/` < `live_board/`, and
  `js_value.rs` precedent) but must not widen visibility myself; then in
  `crates/companion-core/src/live_board/script.rs` delete its copies and
  call `crate::draft_board::script::result_of` etc. Region/tier can only be
  shared after the draft harness store matches live_board's `PrefStore`
  (see #14 RULE: `PrefStore::set_item` no-ops on an unchanged value, the
  draft BTreeMap harness records every set, so switching stores changes
  recorded writes for repeated sets).
- #32: move `pub fn champ_id` from `draft_board/session.rs` (end) to
  `crates/companion-core/src/assets_url.rs` next to `champ_by_id`; update
  the re-export in `crates/companion-core/src/draft_board.rs`
  (`pub use session::{champ_id, ...}`) and callers in
  `draft_board/banner.rs`, `draft_board/session.rs` (internal closure),
  `live_board/mayhem.rs`. Placement only; behavior of the function is
  unchanged (#83 RULE: it stays exact-match, unlike fuzzy
  `builds_model::champion_by_name`).
- #70: `crates/companion-core/src/settings_model.rs:250` `pub fn js_string`
  duplicates `crate::js_value::js_string` except for None handling (session
  `template` already aliases `js_string_opt`). Replace settings_model's
  body with a call to `js_value::js_string` (keep its pub signature).
- #100 (covers #103): `champ_id` normalizes every catalog name/slug on each
  call. Real fix belongs in `assets_url.rs`: build a normalized
  name/slug -> id index once when `Assets.champs` is set (or a
  `OnceLock`/cache field on Assets) and look up in O(1). Merely rebuilding a
  Vec per call is still O(n) allocations.
- #102 (covers #119/#122): `DraftSession::view(lang).visible` clones the
  whole BoardView for a bool. Add e.g.
  `pub fn board_visible(&self) -> bool` in session.rs (phase ChampSelect &&
  !in_game() && any block shown — lang-independent) and switch the callers:
  `crates/companion-app/src/live/board/mod.rs:468`
  (`session.peek().view(lang).visible`),
  `crates/companion-core/src/live_board/board.rs:924` (`draft_visible`),
  `crates/companion-core/src/live_board/script.rs` `sync_draft`. I did not
  add the helper without its callers (would be dead pub API).
- #107: `BoardLabels` snapshot as a second translation mechanism. Replace
  its fields with lang + `t()` calls at the app render sites
  (`crates/companion-app/src/live/draft/teams.rs`, `pick_advisor.rs`,
  `mod.rs` label plumbing) and remove the snapshot from `BoardView` —
  touches the pub view-model API used by app components and SSR tests.
- #120: `BoardLabels::new` clones ~20 static strings per `view()` call.
  Switching `BoardLabels` fields to `Cow<'static, str>` (French
  baguettify stays Owned) changes the field types consumed in
  companion-app draft components — do it together with #107 or as its own
  cross-crate change.
- #142/#145: `crates/companion-app/src/i18n_ctx.rs:15` `lang_of(&PrefStore)`
  is token-identical to core `i18n::ui_lang`; replace its body with
  `companion_core::i18n::ui_lang(prefs)` (drop the now-unused
  `Lang::from_code` path). Profile chain part of #142:
  `crates/companion-core/src/profile_history/time.rs:16` does
  `Lang::from_code(lang).unwrap_or(Lang::En)` on a `&str` — either keep
  (it is already the canonical one-liner) or add a
  `Lang::from_code_or_en` helper in i18n.rs centrally and use it there;
  do not add it unused from this ticket.
- #146: `crates/companion-overlay/src/app.rs:147` `lang_of(&str)` =
  `Lang::from_code(language).unwrap_or(Lang::En)`. It takes a `&str`, not a
  PrefStore, so it cannot call `ui_lang`; inline `Lang::from_code` at its
  ~15 call sites or keep it as the crate-local spelling. Outside owned.
- #154: the 60_000 backoff is defined three times for the same JS constant:
  `item_status::REVALIDATE_BACKOFF_MS` (canonical, sorts first),
  `meta_chain::FAILURE_LOCK_MS`, and `overlay/next_buy::REVALIDATE_BACKOFF`
  (Duration). In meta_chain.rs replace the const definition with
  `pub use crate::item_status::REVALIDATE_BACKOFF_MS as FAILURE_LOCK_MS;`
  (tests pin the value through the alias), and in overlay/next_buy.rs
  define the Duration from `REVALIDATE_BACKOFF_MS` milliseconds.
- #157: `crates/companion-core/src/meta_chain.rs:592` `lock_end` is
  identical to `item_status::failed_until_ms` (both backoff constants are
  60_000, pinned by tests in both files). Replace lock_end's body with
  `crate::item_status::failed_until_ms(now_ms, retry_after_ms)` or delete
  lock_end and call `failed_until_ms` at its two sites (meta_chain.rs:524,
  :539).
- Follow-up to #159 (not a separate verdict row):
  `ItemLoads::table_locale` (item_status.rs) is used by
  `crates/companion-core/tests/item_status.rs` AND
  `crates/companion-backend/tests/item_freshness.rs:483`;
  `loads_in_flight` only by the backend test (:555). Backend's dev-dependency
  on companion-core does not enable `test-support`, so gating them now
  would break backend tests. To finish: enable
  `companion-core = { path = "../companion-core", features = ["test-support"] }`
  in companion-backend's dev-dependencies (manifest — central, never-touch
  list), then gate both methods exactly like `is_running`.

## Bugs

- #57 (covers #92/#94) — JADE champion-id offset bypassed in two places.
  `Assets::champ_by_id` (assets_url.rs:253) resolves ids 60000–60999 to the
  base champion (60015 = Sivir), and session.rs `champ_name`/`champ_icon`
  already go through it. But `draft_board/banner.rs:98` `catalog_name`
  reads `assets.champs.get(&id)` directly, and session.rs slug lookups in
  `settle_meta` (`env.assets.champs...get(&champion)`) and `settle_items`
  do the same. Trigger: a JADE (special-mode) payload whose champion id is
  in the 60000 block (e.g. 60015) reaches the banner or the live
  recommendation chain. Wrong result: banner name resolution misses the
  base champion (falls back to `#60015`-style text) and `settle_meta`
  returns early with no `Recommendations` request (slug lookup is None),
  while name/icon rendering for the same id works. Fix (behavior change,
  hence BUG not DONE here): use `assets.champ_by_id(id)` in banner.rs
  `catalog_name` and in the two session.rs slug lookups. Not implemented
  in this ticket per rule 4.

## Checks for the orchestrator

No builds/tests/linters were run (per ticket). Suggested gates:

1. `scripts/gates.sh rust` (fmt --check, clippy -D warnings, tests of both
   workspaces) — the session.rs refactor (precomputed matchups, deferred
   init locals, advisor pick narrowing) is the part most worth a compile.
2. Core targeted tests: `cargo test -p companion-core draft_board` (golden
   replay through the gated script harness covers render_pick_card,
   render_matchups, advisor_pick, end_match reuse, storage keys),
   `cargo test -p companion-core --test i18n` (insert gating),
   `cargo test -p companion-core --test item_status --test catalog_loads
   --test overlay_next_buy` (is_running/of_table gating, status_of,
   Manifest narrowing).
3. Cross-crate consumers of gated items: companion-app tests
   `live_draft_ssr` / `live_board_ssr` (script harness via test-support
   dev-dep; `live_match` gating), companion-overlay catalog tests
   (`is_current` untouched, still prod), companion-backend tests
   `item_freshness` / `static_data` (`table_locale`, `loads_in_flight`,
   `is_fallback` deliberately left pub — these must still compile/pass).
4. `npm run verify` only if the orchestrator's policy requires it for
   core-only changes; no markup, tokens, i18n keys or golden files changed
   (`BoardLabels.loading_title/body` kept, `AdvisorRow.pick` is not
   serialized into any golden — verified in tests/draft_board.rs advisor
   conversion).
5. Watch for a rustdoc-only intra-doc link warning:
   `item_status.rs` doc on `evidence_complete_of` links
   [`CatalogStatus::of_table`], which is now cfg-gated out of the shipped
   build (normal `cargo build`/`test` are unaffected).

