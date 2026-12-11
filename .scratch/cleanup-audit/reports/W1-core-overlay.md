# W1-core-overlay — worker report

Totals over owned paths (`git diff --stat` on owned paths): 20 files changed,
102 insertions, 214 deletions. No builds/tests/linters were run (per ticket);
all deletions were re-searched (`rg -w` over `crates/`, `tests/`, `tools/`,
`scripts/`).

## Done

- C-06 (owned part) — `crates/companion-core/src/overlay/next_buy.rs`: deleted
  `VERSION_TTL` (only occurrence was its definition). −4 lines.
- C-06 (owned part) / DC-core-cards-kimi-p3:F2 (partial) / ARCH-core-muse:F8
  (partial) — `crates/companion-core/src/overlay_control.rs`: deleted
  `is_disposed()` (only occurrence was its definition). −4 lines. `dispose()`
  kept, see "Needs test-support feature".
- DC-core-ov-kimi-p1:F1 (partial) — `crates/companion-core/src/overlay/item_diff.rs`:
  deleted `CatalogEntry::new` (zero callers; type is built via
  `#[serde(from = "Value")]`/`From<Value>`). −6 lines.
- DC-core-ov-kimi-p3:F4 / DC-core-ov-terra:F3 / DC-core-ov-muse:F2 /
  ARCH-core-muse:F7 (VERSION_TTL part) — see C-06 line above. `REVALIDATE_BACKOFF`
  kept: re-exported by `companion-overlay/src/catalog.rs:101` and used by
  `companion-overlay/tests/panel_skills.rs`.
- DC-core-ov-kimi-p3:F2 / DUP-cross-crate-sol-p3:F3 —
  `crates/companion-core/src/overlay/next_buy.rs`: extracted the shared
  preamble of `active_build_source`/`active_build_champion` into private
  `picked_build(&Value, &Value, Option<&str>)`; both wrappers now call it.
  Also narrowed `active_build_source` to private (no caller outside the file).
  +33/−49 lines in the file overall (incl. VERSION_TTL).
- DC-core-ov-kimi-p2:F04 — `crates/companion-core/src/overlay/jungler.rs`:
  extracted the duplicated centre-alpha expression into `center_base()`, used
  by `blob_specs` and `center_alpha`. Part of +15/−13 in the file.
- DC-core-ov-kimi-p2:F02 — `crates/companion-core/src/overlay/minimap_layer.rs`:
  deleted unused getters `MinimapController::live()` and `::manual()`
  (no `.live()`/`.manual()` call on a `MinimapController` anywhere; all other
  `.live()` hits are other types). +1/−11 lines.
- DC-core-ov-muse:F6 / DC-core-ov-kimi-p2:F05 (visibility) — narrowed `pub` to
  private for items proven file-local by a whole-repo `rg -w` scan (name
  occurs in no other file, `src`+`tests` of all crates, `tools`, `scripts`;
  each kept item still has an in-file caller, mostly via the golden
  `dispatch` functions, which stay `pub`):
  - `overlay/augments.rs`: `card_anchor`, `badge_layout`
  - `overlay/inhibitors.rs`: `DURATION_S`, `SHADOW_DIRS`
  - `overlay/jungler.rs`: `ACTIVE_UNTIL_OPTIONS`, `describe_jungler`,
    `spread_factor`, `unseen_factor`, `heat_color`, `center_alpha`,
    `probability_fresh`, `fade_plan`
  - `overlay/jungle_route.rs`: `admit_live`, `validate_response`,
    `camp_locators`, `compute_points`, `format_clock`, `marker_metrics`
  - `overlay/jungler_page.rs`: `render_heat` (method)
  - `overlay/minimap_layer.rs`: `geometry_live`
  - `overlay/minimap_tool.rs`: `number_input_value`
  - `overlay/next_buy.rs`: `active_build_source`
  - `overlay/panels.rs`: `panel_hold_visible`
  - `overlay/relics.rs`: `IDS`, `SPAWN_OFFSET`, `view_from`,
    `outline_shadow`, `drawables`
  - `overlay/timeline.rs`: `AXIS_WIDTH`
  - `overlay/wards.rs`: `CONTROL_WARD_ID`
  - `overlay_cards/model.rs`: `modules_on`, `polled_keys`, `svg_text`
  - `overlay_cards/relic.rs`: `valid_snapshot`
  Each is a one-word change (2 lines in diff stat). Types that appear in a
  `pub` signature or `pub` field were deliberately not narrowed.
- DC-core-ov-kimi-p3:F1 (partial) — `panel_hold_visible` narrowed (above);
  `finite_or_null` was already private. `dispatch` and `Tone::class`: see
  "Needs test-support feature".
- DUP-core-a-muse:F8 / DC-core-ov-muse:F5 (anchor-serialization part) —
  `crates/companion-core/src/overlay/mod.rs`: added `pub(crate) fn
  anchor_values(&Geometry)`; `inhibitors.rs` and `relics.rs` `From<&Geometry>`
  impls now call it instead of duplicating the map closure. +10/−1 in mod.rs.
- DC-core-cards-kimi-p3:F3 — `crates/companion-core/src/overlay_cards/jungle.rs`:
  deleted the jungle `Controller` emissions counter (ticket calls it
  `JungleSettings::emissions`; the symbol is `Controller`'s — `JungleSettings`
  has no such field): field + doc, `emissions()` getter, and all 5 increments
  in `accept`/`hydrate`/`begin_set`/`finish_set`. Every `.emissions()` caller
  in the repo is on `OverlayControl`, none on this type. −13 lines.
- DC-core-cards-kimi-p3:F6 — `crates/companion-core/src/overlay_cards/preview.rs`:
  deleted `PreviewState::page()` (no caller; repo-wide `.page()` hits are the
  profile collection type) and the never-read `PaintedPreview::sample` field
  plus its two writes in `Frame::paint` (all readers use
  background/icon/name/total/scale/components/note/`text()`). −7 lines.
- DC-core-cards-muse:F2 — `crates/companion-core/src/overlay_cards/model.rs`:
  deleted `StorageEffects`/`poll_keys` (return value of `storage_changed` is
  discarded by every product caller; struct is not serde/IPC/persisted) and
  changed `OverlayModel::storage_changed` to return `()`. −13 lines of the
  file's +18/−69 (rest is the Inputs dedup below and narrowings). See
  "Deleted tests" for the test edits.
- DUP-core-a-muse:F7 / DC-core-cards-muse:F8 / FE-core-views-muse:F2 /
  ARCH-core-muse:F5 — `crates/companion-core/src/overlay_cards/model.rs`:
  the four hand-built `Inputs` literals in `render_settings`, `begin_detect`,
  `finish_detect`, `begin_confirm` now call the one helper. `inputs()` was
  refactored from `&self` method to `fn inputs(controller, can_open, ctx)` so
  callers can hold the inputs while mutating `self.settings` (disjoint-field
  split borrow); `settings_view` uses it too.

## Deleted tests

- `hold_and_hotkey_changes_ask_for_the_polled_keys_and_nothing_else_does`
  (`crates/companion-core/src/overlay_cards/model.rs`, unit tests) — deleted.
  Proof it only exercised dead code: after the change `rg -n
  "StorageEffects|poll_keys"` over `crates/`+`tests/` returns nothing; before,
  the only readers of `poll_keys` were this test and one assert line in the
  mixed test below. Every product caller discards the return value
  (`companion-app/src/settings/overlay/runtime.rs:198`, `state.rs` ×4, all as
  statements); the live polled-keys path is `push_polled_keys`, which is
  unchanged and still tested (`the_polled_keys_go_out_once_per_change`,
  `companion-core/tests/overlay_cards.rs`).
- Edited, not deleted: `a_storage_change_of_a_card_key_is_a_confirmed_update_of_that_card_only`
  (same file) — removed only the two lines asserting
  `StorageEffects { poll_keys: false }`; all assertions on live behavior
  (confirmed card updates) kept verbatim.

No other tests were deleted or weakened.

## Skipped

- C-06 (non-owned locations) — outside owned paths; see "Needs another area".
- DC-core-ov-muse:F1 — augments golden `dispatch`: only caller is the
  integration test `crates/companion-core/tests/overlay_b.rs`; see
  "Needs test-support feature".
- DC-core-ov-kimi-p1:F1 (FALLBACK_APP_LOCALE part) — see
  "Needs test-support feature".
- DC-core-ov-terra:F1 — `jungle_route`/`jungler`/`augments` golden `dispatch`
  functions: see "Needs test-support feature".
- DC-core-ov-terra:F2 — jungler_page `record`/`take_draws` heatmap protocol:
  see "Needs test-support feature".
- DC-core-ov-terra:F3 (FALLBACK_APP_LOCALE / REVALIDATE_BACKOFF /
  CLDR_COMMIT parts) — FALLBACK: test-support (below); REVALIDATE_BACKOFF is
  live via `companion-overlay` re-export; CLDR_COMMIT kept per ticket note
  (generator provenance in `tools/locale`, plus integration test asserts on it).
- DC-core-ov-kimi-p3:F3 [WAVE2-JS] — `js_truthy` duplicate in next_buy:
  ticket forbids changing WAVE2-JS helpers in this ticket.
- DUP-core-a-muse:F6 — the two private `icon_url(db, id)` copies
  (`overlay/next_buy.rs`, `overlay_cards/preview.rs`) and canonical
  `Assets::icon_url` differ on edges: next_buy requires a non-empty
  `asset_version` (no DB-version fallback, no `id > 0` guard, synthesizes
  `{id}.png` when the image is empty), preview falls back
  asset_version → item_version → version and guards `id > 0` only for the
  synthesized name, `Assets::icon_url` requires a named image and composes
  with `item_icon_url`. Not identical for every input — not merged.
- DUP-cross-crate-muse-p3:F4 — Data-Dragon URL building outside `assets_url`
  (`overlay/next_buy.rs` icon_url, `overlay/item_diff/view.rs`
  `item_icon_url`/`champion_icon_url`/`portrait_url`,
  `overlay_cards/preview.rs` icon_url): inputs differ from `Assets`
  (`ItemDb`+`AssetVersions`, `ChampionTable` slugs vs `Assets`/`ItemEntry`
  maps); routing through `Assets` would need a per-call map conversion
  (allocation) and `portrait_url`'s case-insensitive slug lookup has no
  `Assets` equivalent. Version-fallback chains are already encapsulated in
  `AssetVersions::item_icon`/`portrait`. Not merged.
- DC-core-ov-muse:F3 — `hold_config_for` twice (panels JSON vs prefs typed):
  behavior differs — the JSON version forces `itemdiff` to hold mode even for
  `"always"`, while the typed prefs version keeps `"always"` for every panel
  and `companion-overlay/src/gate.rs` special-cases ItemDiff itself; input
  types (`Option<&Map<String, Value>>` vs `&OverlayHold`) and return types
  (`String` mode vs `HoldMode`) also differ. Not merged.
- DC-core-ov-muse:F4 [WAVE2-JS] — `js_truthy` copies / NaN divergence:
  WAVE2-JS, forbidden in this ticket.
- DUP-cross-crate-muse-p3:F1 [WAVE2-JS] — `truthy` family: WAVE2-JS.
- DC-core-cards-kimi-p3:F5 [WAVE2-JS] — preview-local `truthy`: WAVE2-JS.
- DC-core-cards-muse:F10 [WAVE2-JS] — preview `truthy`/`number`: WAVE2-JS.
- DC-core-ov-muse:F5 (type-merge part) — `PlacementGeometry` (inhibitors) vs
  `RelicGeometry` (relics) not merged: field sets differ (`RelicGeometry`
  also carries `source`+`physical`, which `view_from` reads; merged type
  would change the Deserialize surface and the `From<&Geometry>` output of
  `PlacementGeometry`). The identical anchor serialization was deduped
  instead (see Done, DUP-core-a-muse:F8).
- DC-core-ov-kimi-p3:F1 (dispatch / Tone::class parts) — see
  "Needs test-support feature".
- DC-core-cards-kimi-p2:F5 — `ActionKind::command`: see
  "Needs test-support feature".
- DC-core-cards-kimi-p3:F7 — `proposal()`/`highwater()`: see
  "Needs test-support feature".
- ARCH-core-terra:F4 / FE-core-views-terra:F3 / ARCH-core-terra:F3 /
  DC-core-cards-terra:F3 / DUP-core-a-terra:F6 / DC-core-cards-muse:F3
  [E3-TEST] — registry `has_details()`/`storage_switch()` (and
  FALLBACK_APP_LOCALE in F6): see "Needs test-support feature".
- DC-core-cards-kimi-p3:F2 (dispose part) — kept; see
  "Needs test-support feature". ARCH-core-muse:F8 `dragging_now` part:
  symbol lives in `crates/companion-core/src/live_board/dashboard.rs`
  (not owned) and `rg -w dragging_now` found no occurrence at check time —
  likely already removed by its owner.

## Needs another area

C-06 items outside owned paths (delete after a fresh `rg -w` check there;
line numbers from the ticket, may have shifted):

- `crates/companion-core/src/build.rs:74` — delete the unreferenced item.
- `crates/companion-core/src/item_status.rs:418` — delete the unreferenced item.
- `crates/companion-core/src/live_board/dashboard.rs:606` — `dragging_now`
  (already no occurrence when checked).
- `crates/companion-app/src/data/static_data.rs:694` — delete the item.
- `crates/companion-overlay/src/app.rs:409` and `:1953` (`default_plate`,
  seen at :1955) — delete; for `STARTUP_COMMANDS` either delete or let
  `startup_snapshots()` use it (drift risk per ticket).
- `crates/companion-overlay/src/backend_pipe.rs:22` — delete the item.
- `crates/companion-overlay/src/catalog.rs:552` — delete the item.

## Needs test-support feature

These production items are used only by integration tests (separate crates in
`tests/` directories, or another crate), so `#[cfg(test)]` in the library
cannot cover them. A `test-support` feature (or moving the golden harnesses
into unit tests) would be needed before they can be gated/removed:

- `overlay::augments::dispatch`, `overlay::jungle_route::dispatch`,
  `overlay::jungler::dispatch`, `overlay::panels::dispatch` — used by
  `crates/companion-core/tests/overlay_b.rs` (golden cases). Covers
  DC-core-ov-muse:F1, DC-core-ov-terra:F1, DC-core-ov-kimi-p3:F1 (dispatch part).
- `overlay::timeline::Tone::class` — used by
  `crates/companion-core/tests/overlay_timeline.rs:31,39,40`.
  Covers DC-core-ov-kimi-p3:F1 (Tone part).
- `overlay::callouts::FALLBACK_APP_LOCALE` — used by
  `crates/companion-core/tests/overlay_callouts.rs:272`.
  Covers DC-core-ov-kimi-p1:F1, DC-core-ov-terra:F3, DC-core-ov-muse:F2,
  DUP-core-a-terra:F6 (this symbol).
- `overlay::app_locale::CLDR_COMMIT` — used by
  `crates/companion-core/tests/overlay_app_locale.rs:147`; the generator
  `tools/locale/export-cldr-locale-data.mjs` also references the value for
  provenance in the generated `data.rs`. Covers DC-core-ov-terra:F3 (this part).
- `overlay::jungler_page` heatmap recording (`HeatRenderer::record`/
  `take_draws`, `Fade::log`) — used by
  `crates/companion-core/tests/overlay_jungler_page.rs:171-187` directly and
  via `companion-overlay/src/store.rs:925-933` wrappers
  (`jungler_record`/`jungler_take_draws`) by
  `crates/companion-overlay/tests/jungler_replay/mod.rs:259,268,412`.
  Covers DC-core-ov-terra:F2.
- `overlay_cards::control::ActionKind::command` — used by
  `crates/companion-core/tests/overlay_cards.rs:541`,
  `crates/companion-app/tests/overlay_chains.rs:508`,
  `crates/companion-app/tests/overlay_ssr.rs:899`. Product maps the same
  actions through `CommandName` in `companion-app/src/settings/overlay/runtime.rs:551`.
  Covers DC-core-cards-kimi-p2:F5.
- `overlay_cards::jungle::JungleSettings::proposal` — used by
  `crates/companion-app/src/state.rs` tests (:1245,:1254) and
  `crates/companion-app/tests/overlay_chains.rs:1351,1360,1380,1409`.
  Covers DC-core-cards-kimi-p3:F7 (proposal part).
- `overlay_cards::relic::RelicState::highwater` — used by
  `crates/companion-core/tests/overlay_cards.rs:683,692`.
  Covers DC-core-cards-kimi-p3:F7 (highwater part).
- `overlay_cards::registry::CardDef::has_details` and
  `overlay_cards::registry::storage_switch` — used by
  `crates/companion-core/tests/overlay_cards.rs:192,210,218`.
  Covers ARCH-core-terra:F4, FE-core-views-terra:F3, ARCH-core-terra:F3,
  DC-core-cards-terra:F3, DUP-core-a-terra:F6, DC-core-cards-muse:F3.
- `overlay_control::OverlayControl::dispose` — used by the golden harness in
  `crates/companion-core/tests/profile.rs:480,486` (cases in
  `tests/golden/overlay_control.json`). Covers DC-core-cards-kimi-p3:F2
  (dispose part).

## Checks for the orchestrator

- `cargo fmt --all -- --check` in both workspaces (root + `crates/companion-app`):
  all edits were hand-formatted to match the surrounding style; the new
  `inputs()`/`picked_build()` signatures are the most likely reflow candidates.
- `cargo clippy --all-targets --all-features -- -D warnings` in both
  workspaces: watch for dead-code on any narrowed private item and for
  private-interface/doc-link warnings around the narrowed items.
- `cargo test` (root workspace), focused first:
  `cargo test -p companion-core --test overlay_b --test overlay_a --test overlay_cards --test overlay_callouts --test overlay_app_locale --test overlay_timeline --test overlay_jungler_page --test profile --test prefs`
  — covers golden dispatches, storage_changed signature change, disposed
  golden cases, and the deleted unit test file (`overlay_cards/model.rs`
  unit tests run via `--lib`).
- `cd crates/companion-app && cargo test` — `overlay_chains`/`overlay_ssr`
  exercise `storage_changed` (now `()`-returning) and `ActionKind::command`
  (kept); most likely to show a borrow/signature problem in the `Inputs`
  split-borrow refactor (`render_settings`/`begin_detect`/`finish_detect`/
  `begin_confirm`).
- `cargo test -p companion-overlay` — `panel_skills` (uses the kept
  `REVALIDATE_BACKOFF` re-export) and `jungler_replay` (record/take_draws kept).
- Full gates afterwards: `scripts/gates.sh rust` and `scripts/gates.sh win`;
  `npm test` as the JS-side sanity check (no JS was touched).
