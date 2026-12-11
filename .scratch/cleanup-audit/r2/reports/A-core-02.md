# A-core-02 — Verdicts and changes

167 findings verified against the current code (repo-wide searches across all six
crates' `src`/`tests`, `tests/preview`, `tools`, `scripts`). Edits only inside the
seven owned paths; two of them (`draft/live_matchup.rs`, `draft_board.rs`) needed no
change. Counts: DONE 17 · ALREADY 8 · FALSE 7 · DUP 104 · RULE 17 · CROSS 7 · BUG 1 ·
NOCHANGE 6.

## Done

- `crates/companion-core/src/champs_model.rs`
  - `locale_compare` (#46): compares the three key levels as iterators instead of
    collecting three `Vec`s per comparison. `Iterator::cmp` is the same
    lexicographic order as comparing the collected vectors; the key functions are
    pure, so the result is identical for every input.
  - `QUICK_PICK_LIMIT` (#49): `pub const` → private `const`. Repo-wide search: the
    only references are the definition and the `truncate` in `quick_pick_ids` in the
    same file; no test or other crate names it.
  - `MayhemHub::pool_load` / `champ_load` (#3): gated with
    `#[cfg(any(test, feature = "test-support"))]`, same pattern as
    `MAYHEM_VISIBLE_CARDS`. Repo-wide search: the only callers are the `#[cfg(test)]`
    module in `companion-app/src/champs/mod.rs` (lines 1649–1749) and the core
    integration tests in `tests/champs_model_rules.rs`; product code draws through
    `view()`.
  - `TierSelection::new` (#31): uses `tier_role_disabled(queue)` instead of spelling
    `queue == TierQueue::Sr` a second time. Identical: `tier_role_disabled` is
    defined as `queue != TierQueue::Sr` in the same file.
  - `tier_table` (#43): with a search active, the name looked up during filtering is
    kept and reused for the row view instead of calling `name_of` a second time per
    row. Without a search the lookup still happens only for rows inside the window,
    exactly as before; `total`, window cut and view contents are unchanged for the
    pure catalog lookups every caller passes.
- `crates/companion-core/src/context.rs`
  - Module doc (#50): removed the stale claim that a deleted `src-tauri` file
    forwards to this module. Pure provenance citations (`ui/shared.js`) stay, per
    the no-mass-edit rule for provenance comments.
- `crates/companion-core/src/draft.rs`
  - `DRAFT_TRAITS`, `PlanPhase`, `plan_action_key` (#86): `pub` → `pub(crate)`.
    Repo-wide search: zero references outside this file; the golden harness reaches
    the plan only through `generate_level_plan` serialization.
  - `trinket_advice` (#78): local `DRAFT_POSITIONS` list deleted; the membership
    test is now `canonical_role(&pos).is_none()` from `context`. After
    `normalize_role`, `canonical_role` admits exactly the same five roles.
  - `draft_trait_compare` (#77): the inline `a.count > e.count …` chain is now
    `sign(a.count - e.count)`. Identical for every value `count()` can produce: it
    never yields NaN, and `Inf - Inf = NaN` has sign 0, matching the equal branch;
    overflow to ±Inf keeps the comparison's sign.
- `crates/companion-core/src/draft_board/banner.rs`
  - Private `Spec`/`Slot` deleted (#104): `banner_matchup` now works on
    `live_matchup::LiveMatch`/`Slot` directly. The live path drops the field-by-field
    conversion clone; the champ-select fallback builds a `LiveMatch` with
    `LaneKind::SoloLane` when exactly one lane opponent exists and
    `LaneKind::NoLane` otherwise, which is exactly the old `has_lane` boolean
    (`kind.has_lane()`), the old empty role and the same ally/opponent slots. All
    reads (`role`, opponents, `!has_lane` for `with_role`) map one-to-one.
  - `enemy_slots` helper (#124): replaces the two identical
    `js_number(championId)` filter chains (lane opponents and all enemies) in
    `banner_matchup`; predicate `id != 0.0 && !id.is_nan()` and iteration order
    unchanged.
  - Visibility (#145): `BannerInputs` (struct and fields), `banner_matchup`,
    `second_line`, `resolve_champion` and `BannerView::initial` narrowed to
    `pub(crate)`. Repo-wide search: the only callers are `draft_board::session` and
    `draft_board::script` inside the same crate; `BannerView`/`MatchupView`/
    `MatchupChip` stay `pub` because companion-app reads their fields in `topbar.rs`
    and `live/board/mod.rs`.
- `crates/companion-core/src/draft_board/context.rs`
  - `item_context_with` (#155): delegates through a clone (`asset_version` replaced,
    then `item_context()`) instead of repeating `to_json`'s
    insert/`shift_remove` of `assetVersion` and re-entering `from_json`. `to_json`
    on the clone produces exactly the object the manual edit produced, so
    `ItemContext::from_json` sees identical input.
  - `number_or_zero` (#156, #166): body now delegates to
    `crate::js_value::number_simple_opt` with the NaN fold, and the function is
    private. Equivalence on every JSON shape: missing → NaN → 0 (was 0); bool
    true/false → 1/0 (was 1/0); number → value (was value or 0 for the impossible
    NaN number); string trimmed, empty → 0, parse failure → 0 (was identical);
    null/array/object → 0 (was 0). Only caller is `from_payload` in the same file.
  - `from_payload`, `item_context_with` (#159): `pub` → `pub(crate)`; the only
    callers are in `draft_board::session` (lines 1059, 1259). `item_context` stays
    `pub` (companion-app `live/draft/mod.rs:451`).
  - `MatchContext` fields `session_key`, `generation`, `game_id`, `region`, `tier`
    (#167): `pub` → `pub(crate)`. They are read and the struct is built only in
    `draft_board::session` (same crate); companion-app reads `game_patch`,
    `asset_version`, `key()`, `item_context()`, `champion_id()`, which stay public.

## Deleted tests

none — no test was deleted, skipped or weakened. `pool_load`/`champ_load` and
`MAYHEM_VISIBLE_CARDS` remain reachable from tests through the existing
`test-support` feature of companion-core (enabled by the dev-dependencies of core,
overlay and app).

## Cross

- #26 (trends rank table): in `crates/companion-core/src/trends.rs`, derive
  `VALID_TIERS` from `champs_model::RANK_OPTIONS` values and implement
  `tier_label` from `RANK_OPTIONS` (`label: None` → `"champions.tier.all"`). The
  canonical table is already `pub` in the owned file; the edit is in trends.rs.
- #40 (region default): delete `settings_model::region_or_default`
  (`settings_model.rs:513`, value-identical to `champs_model::rec_region` except
  `&str` vs `String`) and switch its callers (`settings/app.rs`,
  `onboarding.rs`) to `champs_model::rec_region(...).to_owned()`-free code.
- #41 (UTF-16 length idiom): add `pub(crate) fn utf16_len` to
  `crates/companion-core/src/js_value.rs` (not owned) and use it in
  `builds_model/champions.rs:71`, `profile_overview/accounts.rs:43`,
  `items/import.rs:225` and `champs_model::js_len`.
- #42 (deep_dive_key): make `champs_model::augment_key` `pub`, change the caller in
  `crates/companion-app/src/champs/mod.rs:330` to `augment_key`, delete
  `deep_dive_key`.
- #59 (backend queue IDs): the Arena/Mayhem ID sets are repeated in
  `companion-backend/src/augment_selection.rs:17-19,309-310,578` and
  `augment_overlay.rs:787` with name-gated semantics that differ from
  `context::mode`; centralise them in one backend-local helper there (not by calling
  `context::mode`).
- #105 (BannerInputs vs Env): delete `BannerInputs` and let `banner_matchup` take
  the `Env` fields it needs (assets/lang/rec_pos/browse_*) plus `own_id`; the
  construction site is `draft_board/session.rs:741`, outside the owned paths.
- #106 (double resolve_champion): in `draft_board/session.rs`, resolve once in
  `refresh_banner` (line 730) and pass the resolved `own_id` into
  `refresh_banner_matchup` (line 740) instead of resolving again.

## Bugs

- #143 (banner vs-label raw keys): `banner_matchup` builds the lane label with
  `t(&format!("pos.{}", role.to_lowercase()), lang)`. For `SUPPORT`, `BOTTOM`,
  `UTILITY` and `MIDDLE` this yields `pos.support`, `pos.bottom`, `pos.utility`,
  `pos.middle`, none of which exist in `assets/i18n.json` (only `pos.top`,
  `pos.jungle`, `pos.mid`, `pos.adc`, `pos.sup`, `pos.auto`), so `t` returns the raw
  key and the banner shows e.g. `· pos.support vs …`. Trigger: a SUPPORT lane
  opponent in champ select (rec_pos `SUPPORT`), or a live solo lane whose own
  position is spelled `SUPPORT`/`UTILITY`/`BOTTOM`/`MIDDLE` with a named opponent.
  Not fixed here: replacing the format string with `role_label` changes UI output,
  which rule 4 reserves for the BUG verdict.

## Checks for the orchestrator

- `cargo fmt --all -- --check`, `cargo clippy --all-targets --all-features -- -D warnings`
  and `cargo test` in both workspaces (`scripts/gates.sh rust`): the visibility
  narrowings (`plan_action_key`, `PlanPhase`, `DRAFT_TRAITS`, banner functions,
  `BannerInputs`, `MatchContext` fields/methods) and the `test-support` gating of
  `pool_load`/`champ_load` are the compile-risk items; every symbol was re-searched
  repo-wide after editing, but no build was run here.
- Confirm companion-app's dev-dependency enables `companion-core/test-support` (the
  ticket states it does) so its `#[cfg(test)]` MayhemHub tests still see
  `pool_load()`/`champ_load()`.
- Golden pins to watch: `tests/golden/draft.json` (`deriveBotDuo` pair,
  `scopeMatchups` synergies, `normalizeDraftIntel` heuristic/allyKnown),
  `context.json`, and `draft_board.json` (banner vs-line still shows the raw
  `pos.*` keys from #143 — a fix there will change golden output deliberately).
- `npm run verify` only if the orchestrator wants the full preview gate; this ticket
  changed no markup, i18n keys, events or persisted shapes.
