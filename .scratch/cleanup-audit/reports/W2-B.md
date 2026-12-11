# W2-B report: test oracles behind `test-support` in companion-core

Implemented per `.scratch/cleanup-audit/tickets/W2-B.md`. Mechanism followed
exactly: `[features] test-support = []` in companion-core, self dev-dependency
so the crate's own integration tests build the library with the feature,
`#[cfg(any(test, feature = "test-support"))]` gates with a short English
comment at each gate group, and dev-dependency feature enablement in the
crates whose tests use gated items. Nothing deleted, no behavior, signature,
wire name, storage key or golden file changed, no test file edited.
`crates/companion-core/src/js_value.rs` (added since the ticket was written)
was not touched and is not gated.

Every candidate below was verified by searching `crates/*/src` (including
`#[cfg(windows)]` and wasm/preview code in companion-app) and classifying
hits inside `#[cfg(test)]` modules as test-only. Items with any product user
were left ungated (see "Left ungated").

## Manifest lines added

- `crates/companion-core/Cargo.toml`: `[features] test-support = []`, plus
  under `[dev-dependencies]`: `companion-core = { path = ".", features = ["test-support"] }`.
- `crates/companion-overlay/Cargo.toml`: `[features] test-support = ["companion-core/test-support"]`,
  plus under `[dev-dependencies]`: `companion-overlay = { path = ".", features = ["test-support"] }`.
- `crates/companion-app/Cargo.toml`: under `[dev-dependencies]` only:
  `companion-core = { path = "../companion-core", features = ["test-support"] }`
  (app tests and app `#[cfg(test)]` modules use the script harnesses,
  `ActionKind::command`, `JungleSettings::proposal`, `TrendsPage::context`/`seq`
  and the pet helpers).
- `crates/companion-backend/Cargo.toml`, `crates/companion-ipc/Cargo.toml`:
  **no line added**. Searched their `tests/` and `src/` (including test
  modules): no use of any gated item. companion-win likewise has no test use
  and is outside the owned paths.

## Gated items (path, symbol)

Whole modules:

- `crates/companion-core/src/draft_board.rs` — `pub mod script` (incl. `run`,
  `oracle_assets`, `ScriptStep`, `result_of`/`wait_result`).
- `crates/companion-core/src/live_board.rs` — `pub mod script` (incl. `run`,
  `oracle_catalog`, `ScriptStep`).

Golden dispatchers and their dispatch-only private helpers (helpers gated
with the same cfg so the feature-less product build has no dead code;
helpers with a product caller stayed, see below):

- `crates/companion-core/src/overlay/augments.rs` — `dispatch`, `badge_layout`,
  `metrics_json`.
- `crates/companion-core/src/overlay/jungle_route.rs` — `dispatch`,
  `validate_response`, `step_json`, `camp_locators`, `compute_points`,
  `point_steps`, `marker_metrics`.
- `crates/companion-core/src/overlay/jungler.rs` — `dispatch`,
  `describe_jungler`, `center_alpha`.
- `crates/companion-core/src/overlay/panels.rs` — `dispatch`,
  `panel_hold_visible`, `finite_or_null`.

Build store / parse:

- `crates/companion-core/src/build.rs` — `BuildData::parse`, `check_container`,
  `check_build`, `BuildStore` (struct + impl, incl. `builds_raw`).

Trends:

- `crates/companion-core/src/trends.rs` — `TrendsController` (struct + impl),
  `default_context`, `game_length_label`.
- `crates/companion-core/src/trends/page.rs` — `TrendsPage::context`,
  `TrendsPage::seq`, `TrendsPage::restore`.
- `crates/companion-core/src/trends/chart.rs` — `POINT_HOVER_RADIUS`.

Layout / minimap:

- `crates/companion-core/src/layout.rs` — `FlatLayout`, `flat_apply`.
- `crates/companion-core/src/minimap.rs` — `MAP11_WORLD_SIZE`, `world_size`,
  `project_world`, `OPGG_ARAM_HEAL_ANCHORS_280`.

Overlay cards / control:

- `crates/companion-core/src/overlay_control.rs` — `OverlayControl::dispose`.
- `crates/companion-core/src/overlay_cards/control.rs` — `ActionKind::command`
  (only the method; `args` stays, product use in
  companion-app `settings/overlay/runtime.rs`).
- `crates/companion-core/src/overlay_cards/registry.rs` — `CardDef::has_details`,
  `storage_switch`.
- `crates/companion-core/src/overlay_cards/jungle.rs` — `JungleSettings::proposal`.
- `crates/companion-core/src/overlay_cards/relic.rs` — `RelicState::highwater`.
- `crates/companion-core/src/overlay/timeline.rs` — `Tone::class` (method only).
- `crates/companion-core/src/overlay/callouts.rs` — `FALLBACK_APP_LOCALE`.
- `crates/companion-core/src/overlay/app_locale.rs` — `CLDR_COMMIT`, and the
  underlying `data::CLDR_COMMIT` in `overlay/app_locale/data.rs` (same gate,
  so the feature-less build does not warn about the now-unused constant; the
  value line itself is unchanged for the locale generator).
- `crates/companion-core/src/overlay/jungler_page.rs` — `Page::record`,
  `Page::take_draws` (the heatmap recording the ticket names as
  `HeatRenderer::record`/`take_draws`; the private `Fade::record`/`log` stay
  product code).

Misc test-only projections:

- `crates/companion-core/src/champs_model.rs` — `MAYHEM_VISIBLE_CARDS`.
- `crates/companion-core/src/draft/live_matchup.rs` — `key`.
- `crates/companion-core/src/profile.rs` — `pool_matches`.
- `crates/companion-core/src/profile_overview/sidebar.rs` — `recap_model`
  (`recap_model_of_rows` stays, product use in companion-app `profile/recap.rs`).
- `crates/companion-core/src/assets_url.rs` — `Assets::ability_icon_url`
  (`ability_icon_url_of` stays, product use in companion-app).
- `crates/companion-core/src/i18n.rs` — `key_count`, `Dictionary::len`.
- `crates/companion-core/src/pet.rs` — `grass_after`, `second_offer`,
  `hour_override`, `anim_restored_keeps_reduce` (only `#[cfg(test)]` app
  re-exports/helpers and core tests call them).
- `crates/companion-core/src/prefs.rs` — `keys::rec_elem`, `PrefStore::set_bool`,
  `PrefStore::set_json`.

Overlay wrappers (owned file, pair gated together with the core side):

- `crates/companion-overlay/src/store.rs` — `jungler_record`,
  `jungler_take_draws`, gated `#[cfg(any(test, feature = "test-support"))]`
  against the overlay crate's own new feature.

## Left ungated (with the product user that keeps each)

- `overlay_cards::loadscreen::LiveWrite::command` — product:
  `crates/companion-overlay/src/cli.rs:539,548` (`mutation.write.command()`).
- `overlay::jungler::frame_factor`, `spread_factor`, `unseen_factor` —
  product: `crates/companion-core/src/overlay/jungler_page.rs:959`
  (`pure::frame_factor(frame)`); the first two are its callees. (Considered
  with the dispatch helpers, then reverted after this search.)
- `overlay::timeline::dispatch` — no such symbol exists; `timeline.rs` has no
  `dispatch` function. Only `Tone::class` was gated there.
- `trends::default_context_at`, `trends::fetch_args` — product:
  `trends/page.rs` (`TrendsPage::open`/`load` and its imports).
- `TrendsPage::restore_in_page` and `take_link` — product:
  companion-app `champs/trends/mod.rs` (`page.restore_in_page(...)`).
- `build::BuildData` (type), `BuildError`, `BuildData::to_json` — product:
  companion-app parses builds via serde (`builds/mod.rs`, `data/builds.rs`,
  `champs/detail/actions.rs`) and builds_model; only `parse`/`BuildStore`
  are test-only.
- `minimap::WorldSize`, `OpggHealAnchor` types — stay as the public types
  behind the gated constants/functions (no dead-code risk, tests construct
  through them).
- `profile::pool_match_excluded` — product: `profile_pool.rs:390`.
  `i18n::Dictionary::insert` was not a listed candidate and stays.
- `prefs::LoadingCalibration`, `prefs::RelicTrackerSettings` — no product
  user found in any `src/`, but left ungated per the W1-core-rest note that
  both double as storage-schema documentation (`loadingCalibration_v1` /
  `relicTracker_v1` value shapes); they are a re-export and a 3-line struct,
  so the conservative call keeps them searchable in the shipped API.

## Size estimate

65 gate attributes added across 31 core files plus the overlay `store.rs`.
Lines now excluded from the feature-less product build: roughly
**1,700–1,900** — 1,176 of them the two script harness modules
(`draft_board/script.rs` 420 lines, `live_board/script.rs` 756 lines), the
rest the four dispatchers (~150 lines with their private helpers),
`TrendsController` + `BuildStore`/`parse`/`check_*` (~170), and the smaller
projections.

## Checks for the orchestrator (not run here, per ticket)

Product build without the feature (must compile warning-free, `-D warnings`):

```bash
cargo check --workspace
cargo clippy --all-targets --all-features -- -D warnings   # note: all-features enables test-support, see below
cd crates/companion-app && cargo check
```

Feature-less clippy is the real gate for unused-code warnings in the
product build, so run clippy/check **without** `--all-features` on the lib
targets as well:

```bash
cargo clippy -p companion-core -p companion-overlay --all-targets -- -D warnings
cd crates/companion-app && cargo clippy --all-targets -- -D warnings
```

All-features / test build (dev-dependencies enable `test-support` for every
test target; the app workspace has its own lockfile):

```bash
cargo test --workspace
cargo test --all-targets --all-features
cd crates/companion-app && cargo test
cd crates/companion-overlay && cargo test --test jungler_replay
cargo fmt --all -- --check
```

Expected watch points: unused-import/dead-code warnings in the feature-less
build around the dispatch helpers listed above (each was checked for a
second, product caller before gating), and the jungler replay test in
companion-overlay, which is the one consumer of the gated `store.rs`
wrappers.
