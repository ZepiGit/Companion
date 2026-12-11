# A-core-01 report

Owned paths only were edited: `assets_url.rs`, `build.rs`, `builds_model.rs`,
`builds_model/catalog.rs`, `builds_model/champions.rs`,
`builds_model/import.rs`, `builds_model/view.rs`, `catalog_loads.rs`
(all under `crates/companion-core/src/`). `builds_model/pro_load.rs` and
`builds_model/quick_pick.rs` needed no edit.

## Done

- `assets_url.rs` — extracted `parse_id_rows` (id-keyed row loop: skip
  unparsable ids and rows that do not deserialize); `id_table` and
  `parse_item_db` both call it. Proof of identical behavior: same loop body,
  same skip rules, error texts (`get_static_meta ohne {key}`,
  `get_item_db ohne Item-Tabelle`, empty-table error) unchanged in the
  callers. (Findings 5, 7, 8, 10.)
- `assets_url.rs` — extracted `Assets::portrait_version`
  (`metaVersion || version`, empty filtered) used by `champ_icon_url`,
  `ability_icon_url_of`, `spell_icon_url`, and `Assets::item_asset_version`
  (`assetVersion || itemVersion || version`) used by `icon_url` and
  `item_icon_url`. Identical fallback chains via the existing `fallback`
  helper. (Findings 12, 16.)
- `build.rs` — removed the broken [`BuildData::containers`] intra-doc link
  from the module doc (no such method exists). (Findings 27, 28.)
- `build.rs` — gated `BuildData::to_json` behind
  `#[cfg(any(test, feature = "test-support"))]`, same pattern as
  `parse`/`BuildStore`. Proof: repo-wide search for `.to_json()` on
  `BuildData` finds only cfg(test) unit tests in `builds_model.rs`, the
  gated `BuildStore::save_builds`, and integration tests in
  `crates/companion-core/tests/` (core's dev-dependency enables its own
  `test-support` feature). (Findings 25, 26.)
- `build.rs` — added `pub(crate) fn per_champ_container` borrowing
  `perChamp[<champion>]` when truthy (same lookup and truthy filter as the
  previous `serde_json::to_value` walk), and `view.rs` `BuildList::of` now
  uses it instead of serializing and cloning the whole `builds_v2`
  document per call. (Findings 121, 123, 125.)
- `build.rs` — extracted `take_one` (consume one counted copy) used by
  `effective_build`, `component_discount`, `open_build_entries`,
  `component_gold_rows`, and by `row_views` in `view.rs`. Each site had the
  identical `entry > 0` then decrement shape. (Finding 33.)
- `build.rs` — extracted `open_build_entries` (priceable, not-yet-completed
  entries in saved order, duplicates kept) shared by `next_targets` and
  `remaining_build_targets`. The counts map is local to both functions, so
  walking all entries instead of breaking early in `next_targets` cannot
  change any result. (Findings 29, 32, 34, 35.)
- `builds_model.rs` — extracted `remap_off` (None = keep entry, Some(None)
  = drop, Some(Some(i)) = replace) used by `remove_item`, `move_item`,
  `step_item`. Non-index entries pass through in all three, as before.
  (Findings 47, 55.)
- `builds_model.rs` — extracted `pro_build_name` shared by `import_pro` and
  `save_pro_favorite`; `append_build` (push + set active) used by
  `new_build` and the no-active path of `import_pro`; `upsert_build`
  (replace by name or append, return index) used by `adopt` and
  `save_pro_favorite`. `import_pro` deliberately keeps appending without a
  name lookup, as before. (Findings 48, 50, 51, 54.)
- `builds_model.rs` + `view.rs` — extracted `DEFAULT_BUILD_NAME`
  ("Build 1") shared by `container_mut` and the `BuildList::of` fallback.
  (Finding 116; the app-side literal remains, see Cross.)
- `builds_model.rs` — split gated re-exports: `item_db_from_catalog`,
  `export_text`, `export_item_set` are now re-exported only under
  `any(test, feature = "test-support")`; removed `gold_total` and
  `TAG_PRESETS` from the pub use list and removed `neutral_source_key`
  from it in favor of `pub(crate) use view::neutral_source_key`.
  `BuildEntry` stays re-exported because pub functions outside the module
  (`origin_key`, `tag_chips`, `row_views`) name it in their signatures.
  (Findings 58, 130-134.)
- `builds_model/catalog.rs` — gated `item_db_from_catalog` behind
  `any(test, feature = "test-support")`. Proof: repo-wide search shows the
  only callers are the cfg(test) unit tests in the same file; production
  (`companion-app/src/data/static_data.rs:573`) and all integration tests
  call `item_db_from_catalog_at`. (Findings 68-73.)
- `builds_model/import.rs` — gated `export_text` and `export_item_set`
  behind `any(test, feature = "test-support")`. Proof: only the cfg(test)
  unit tests in the same file call them; no production caller exists
  (the app's `import_export.rs` mentions them in a comment only).
  (Findings 89-92, 96, 97.)
- `builds_model/import.rs` — deleted `ImportOutcome.source`, `.title`,
  `.unrecognized` and the `ImportSource` enum, plus the `unrecognized`
  accumulation in `parse_import`. Proof of zero production readers:
  repo-wide search for `parse_import` finds only
  `companion-app/src/builds/import_export.rs:38` reading `.ids`, and the
  same-file tests. `ImportOutcome` derives only Debug/Clone/PartialEq; it
  is never compared, hashed, serialized, sent over IPC, or persisted.
  Test assertions on the deleted fields were removed; all `.ids`
  assertions kept. (Findings 93-95.)
- `builds_model/champions.rs` — `locale_compare` now compares
  `char_weights` iterators lexicographically instead of building six
  vectors per comparison (iterator lexicographic compare equals vector
  compare, including the shorter-is-less tiebreak); `champion_by_name`
  normalizes once per champion in a single pass (an exact name still wins
  over every partial, strictly-shorter still replaces, first of equal
  length still stays). (Findings 86, 87.)
- `builds_model/view.rs` — narrowed `TAG_PRESETS` to a private const and
  `gold_total` to a private fn (only `tag_chips`/`total_label` in the same
  file use them; repo-wide search finds no other caller, test included),
  and `neutral_source_key` to `pub(crate)` (only other user is
  `rec_model/adopt.rs` in the same crate, reached via the new
  `pub(crate)` re-export in `builds_model.rs`). (Findings 58, 130-134.)
- `catalog_loads.rs` — gated `MetaStep::began` behind
  `any(test, feature = "test-support")`. Proof: repo-wide search shows
  `.began()` on a `MetaStep` only in app test code
  (`data/static_data.rs` test helpers and `open_meta` tests,
  `champs/mod.rs` test helper, `tests/champs_ssr.rs`); production code in
  app and overlay matches on `MetaStep` and reads the `MetaOpen.began`
  field. The app's dev-dependency enables core `test-support`, so its
  tests still compile. (Findings 141, 142.)
- `catalog_loads.rs` — deleted the never-read `Waiting::Meta.locale`
  field (written in `ask_meta`, bound as `locale: _` in
  `manifest_answered`; the locale itself is stored by
  `MetaChain::start_attempt`). (Findings 136-138.)
- `catalog_loads.rs` — extracted `manifest_failure()` shared by
  `manifest_step` and `manifest_answered`, and `ManifestStep::call_order()`
  shared by `ask_items` and `ask_meta`. Identical match arms moved
  verbatim. (Findings 139, 140.)

## Deleted tests

none — no test was deleted. In `builds_model/import.rs` the assertions on
the deleted `ImportOutcome` fields (`outcome.source`,
`outcome.title`, `outcome.unrecognized`) were removed together with the
fields; every `.ids` assertion in those tests is unchanged.

## Cross

- Findings 2, 3, 4 (assets_url): `crates/companion-core/src/overlay/item_diff/view.rs`
  `item_icon_url` (line 398), `champion_icon_url` (417), `portrait_url` (440)
  rebuild the Data Dragon item/champion URLs and the
  `assetVersion || itemVersion || version` / `metaVersion || version`
  fallback chains on their own input types (`f64` id via `whole_id`,
  `ItemDb` items, `ChampionTable` slugs, `AssetVersions`). They cannot call
  `Assets` methods without converting types. Central change: add free
  helpers in `assets_url.rs` (e.g. item/champion URL from a resolved
  version + file/slug) and call them from both `Assets` and
  `overlay/item_diff/view.rs`; also lets the literal hosts in
  `overlay/next_buy.rs:251`, `profile_collection/view.rs:55`,
  `rec_model/skills.rs:122` go away.
- Finding 17 (assets_url consts): `DDRAGON_CDN`/`CDRAGON_LATEST` in
  `assets_url.rs:21-22` are private; make them `pub(crate)` centrally and
  replace the hardcoded literals listed above plus
  `overlay_cards/preview.rs:30` (own `CDN` const). Visibility widening was
  not done in this ticket.
- Findings 30, 31 (JsNumber): three JS-number serializers exist —
  `build.rs` `JsNumber` (Serialize wrapper), `draft.rs::ser_js_number`
  (`serialize_with`, non-finite -> `serialize_none`), `overlay/minimap_layer.rs::js_number`
  (-> serde_json::Value, non-finite -> Null). For serde_json output they
  agree (non-finite becomes null either way), but at the generic
  Serializer level they differ. Central change: one
  `pub(crate)` serializer (e.g. `js_value::ser_js_number` plus a small
  Serialize wrapper) and delete the three copies.
- Finding 36 (progress_counts): `live_board/board.rs:999-1002` and
  `overlay/next_buy.rs:463-466` inline `owned_counts` + `credit_tree` loop
  identical to private `build::progress_counts`. Central change: make
  `progress_counts` `pub(crate)` in `build.rs` and call it from both
  sites (visibility decision).
- Findings 41-45 (truthy): `builds_model.rs` already re-exports the
  canonical `crate::js_value::truthy`. The one remaining copy is
  `crates/companion-app/src/data/builds.rs:36` `fn truthy`, which cannot
  reach the canonical because `js_value` is `pub(crate)` in core. Central
  change: expose a `pub fn truthy` (or a pub re-export) in companion-core,
  delete the app copy, and switch its callers to the core helper. Note the
  app copy omits the NaN guard, which is unreachable for
  `serde_json::Value::Number`, so behavior is unchanged.
- Findings 49, 52, 53 (builds_model/app duplicates): app sites
  `builds/probuilds_card.rs:393-402` and `champs/detail/actions.rs:252-261`
  rebuild the `Pro: <name>` string and predict the favorite toggle
  (`existing == favorite position`) that core's `save_pro_favorite`
  decides; app `data/builds.rs` carries cfg(test) copies
  (`container`, `scope_container`, `favorite_index`, `set_favorite`,
  `toggle_favorite`, lines 53-190) of core's container/favorite logic on
  the whole-document `Value`. Central change: export a pub
  `pro_build_name`-style helper (and ideally the favorite prediction) from
  `builds_model`, and have the app test helpers dispatch
  `BuildAction::ToggleFavorite`/`SetLive` through `apply` instead of
  reimplementing. The same file still has the literal `"Build 1"` in
  `container()` (control of finding 116).
- Finding 67 (boots 900): `catalog.rs:18` owns `const FINISHED_BOOTS_GOLD:
  i64 = 900`; `items/db.rs:362` uses the literal `900`. Central change:
  make the const `pub(crate)` in `builds_model/catalog.rs` and use it in
  `items/db.rs`.
- Finding 99 (LoadSequence): `rec_model/chain.rs` `DetailPage` keeps its
  own `seq: u64` with `is_current(seq) = seq == self.seq` — note `0` is
  current there, unlike `LoadSequence::is_current` where `0` is never
  current; `trends/page.rs` `Page` and the overlay counters do the same.
  Central change: migrate each site to `LoadSequence` only after checking
  the seq-0 edge per site; not a mechanical swap.
- Finding 109 (grouped_number/locale_int): `overlay/next_buy.rs:259`
  `locale_int` is behaviorally identical to `builds_model::grouped_number`
  for every `i64`/`Lang` (en/ko comma, de dot, es dot only from five
  digits, fr U+202F; negative sign handling matches). Central change:
  replace the `locale_int` body with a delegation to
  `crate::builds_model::grouped_number` (keeps the pub API used by core
  and overlay tests) or delete it and update its callers
  (`overlay/next_buy.rs:220`, `tests/overlay_next_buy.rs`,
  `crates/companion-overlay/tests/panel_next_buy.rs`).
- Finding 117 (plan computation): `overlay/next_buy.rs::active_build`
  filters `source.off` (Vec of i64 from JSON) then `effective_build` plus
  an `item_allowed` filter, while `view.rs::row_views` filters
  `entry.off` (Vec of usize) then `effective_build` without the allowed
  filter. Central change: a shared `build.rs` helper taking the off list
  in one representation, then adopt it in the overlay file.
- Finding 118 (gold label): `"{} g"` appears in `view.rs` total_label,
  `live_board/next_buy.rs:194`, `live_board/panel.rs:368`,
  `overlay/next_buy.rs:220` (with a minus sign prefix),
  `overlay_cards/preview.rs:506`, and the app's `builds/list.rs:407`,
  `builds/search.rs:177`. Central change: one `gold_label(value, lang)`
  helper in `builds_model/view.rs` (new pub API decision) adopted at all
  sites.
- Findings 126, 127, 129 (German tag-chip texts): `view.rs::tag_chips`
  hard-codes German titles/texts ("Tag entfernen", "Tag setzen",
  "Eigenen Tag entfernen", "+ eigener", "Eigenen Tag hinzufügen"). No
  i18n keys exist for them (`builds.tagPrompt` is the custom-tag prompt
  only). Central change: add keys to `assets/i18n.json` in all languages,
  return keys (or translated strings) from `tag_chips`, and translate in
  `companion-app/src/builds/list.rs` where `TagChip.text/title` render.
  This changes UI language behavior, so it belongs to a product change,
  not this cleanup ticket.
- Finding 135 (catalog_loads consumers): the
  Waiting -> manifest call -> `take_items`/`take_meta` protocol is
  reimplemented by `companion-app/src/data/static_data.rs` (its
  `take_items`/`take_meta` wrappers around `CatalogLoads`) and again in
  `companion-overlay/src/catalog.rs`. Central change: a deciding helper
  on `CatalogLoads` (e.g. drain all decided answers after
  `manifest_answered`) adopted by both consumers.

## Bugs

- Finding 56 (`BuildAction::redraws_manager`, builds_model.rs): the
  blank-name check uses Rust `str::trim`, which trims the Unicode
  White_Space set (includes U+0085 NEL, excludes U+FEFF), while the
  handlers `new_build`/`rename` trim ECMAScript whitespace via
  `context::is_js_whitespace` (includes U+FEFF, excludes U+0085).
  Trigger/effect: a New/Rename name consisting only of U+FEFF makes
  `redraws_manager()` return true (Rust trim leaves U+FEFF) although the
  handler cancels the action as blank; a name consisting only of U+0085
  makes it return false although the handler creates/renames the build.
  Fix (behavior change, out of scope here): trim with
  `is_js_whitespace` in `redraws_manager`, plus a regression test with
  "\u{feff}" and "\u{85}" names.

## Checks for the orchestrator

- Rust gates per CLAUDE.md: `cargo fmt --all -- --check` (root and
  `crates/companion-app`), `cargo clippy --all-targets --all-features --
  -D warnings` in both workspaces, and `cargo test` in both workspaces
  (or `scripts/gates.sh rust`). On Windows/Git Bash use
  `cargo +stable-x86_64-pc-windows-gnu` for check/clippy/test.
- Targeted suites most likely to exercise this ticket:
  `cargo test -p companion-core` (tests `assets_url`, `build`,
  `builds_model`, `catalog_loads`, `champs_model` incl. the golden
  harnesses — note `BuildData::to_json`, `item_db_from_catalog`,
  `export_text`/`export_item_set` are now test-support-gated and are
  exercised through the test-support feature), then the app workspace
  tests (`data::static_data`, `champs` — `MetaStep::began` is called from
  app test code and relies on the app dev-dependency enabling core
  `test-support`), and the overlay tests (single-threaded, per memory).
- Frontend/Preview gate if the orchestrator wants the full chain:
  `npm run verify` (the `BuildList::of` change must not alter any
  rendered list; golden `builds_model.json` cases pin this).
- Watch specifically for: unused-import warnings in `assets_url.rs`
  (Map import), `view.rs` (imports changed), and dead-code warnings for
  the new helpers if a cfg combination drops their last caller
  (`take_one` is used from both `build.rs` and `view.rs`;
  `per_champ_container` from `view.rs`).
- No CHANGELOG entry was written (ticket scope is the two output files
  plus owned source files only); add one per repo convention when the
  batch lands.