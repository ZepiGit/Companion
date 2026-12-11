# Ticket W2-B: keep test oracles out of the product build of companion-core (`test-support` feature)

## Owned paths
- `crates/companion-core/Cargo.toml`, `crates/companion-core/src/**`
- `crates/companion-overlay/Cargo.toml`, `crates/companion-overlay/src/store.rs` (only the wrappers named below)
- `crates/companion-app/Cargo.toml` (dev-dependency line only), `crates/companion-backend/Cargo.toml` and
  `crates/companion-ipc/Cargo.toml` (dev-dependency line only, and only if their tests need it)

## Context
LoL Companion is a Windows-only Rust desktop app (Dioxus main window, egui overlay process). Repo root is the current working
directory. Crates: `companion-core` (pure logic), `companion-backend` (LCU, live client, providers, SQLite), `companion-app`
(Dioxus app, OWN cargo workspace, depends on core, ipc, backend, overlay, win), `companion-overlay` (egui overlay, depends on core, ipc),
`companion-ipc` (wire contract), `companion-win` (Win32 layer, depends on backend, ipc). The same app crate also builds for wasm
(`#[cfg(target_arch = "wasm32")]`) for the preview/Playwright suite. `#[cfg(windows)]` code is live product code.

You implement findings of a read-only cleanup audit that the audit lead verified against the code at commit `5d12682`.
Three commits landed since, so line numbers may have shifted and locations are often truncated ("…"): locate every item by its
symbol names. The items below are grouped by file. The same issue is often reported by several auditors; treat those as one item.


## Background
`companion-core` carries golden/oracle replay drivers and other items that only tests use, as unconditional `pub` code in the
product build: the script harnesses `draft_board::script` and `live_board::script`, the `dispatch` entry points of the overlay
view-models, `TrendsController`, `BuildStore` and its `check_*` functions, and more (full list below). They cannot be
`#[cfg(test)]` because integration tests (`crates/companion-core/tests/*.rs`) and tests of other crates
(`crates/companion-app/tests`, `crates/companion-app/src/**` test modules, `crates/companion-overlay/tests`) use them.
Decision of the owner: put them behind a Cargo feature `test-support`; delete nothing; every test stays.

## Mechanism (follow exactly)
1. `crates/companion-core/Cargo.toml`: add `[features]` with `test-support = []`, and under `[dev-dependencies]` the
   self-reference `companion-core = { path = ".", features = ["test-support"] }` so that the crate's own integration tests
   build the library with the feature (this is the standard Cargo pattern; resolver 2 keeps dev-dependency features out of
   normal builds).
2. Gate test-only items with `#[cfg(any(test, feature = "test-support"))]`. Gate whole modules at the `mod` declaration where the
   whole module is test-only (`pub mod script;`), single items otherwise. Imports, helper functions, constants and types that are
   used only by gated items must get the same gate, otherwise the product build warns about unused code. Add a short English
   comment at each gate site group saying that this is replay/test support kept out of the shipped build.
3. Other crates whose TESTS use gated items enable the feature for tests only, through a dev-dependency:
   `companion-core = { path = "../companion-core", features = ["test-support"] }` under `[dev-dependencies]` (the normal
   dependency line stays without the feature). Do this for `companion-app` (its tests use the script harnesses and the items
   listed below) and for every other crate where your search finds a test user.
4. `companion-overlay`: `src/store.rs` has wrappers (`jungler_record`, `jungler_take_draws`, around lines 925-933) over the core
   heatmap recording that only `crates/companion-overlay/tests/jungler_replay` uses. Add `[features] test-support =
   ["companion-core/test-support"]` to the overlay manifest, gate these wrappers the same way, and add the overlay self
   dev-dependency `companion-overlay = { path = ".", features = ["test-support"] }`. If gating the core side of this pair is
   not possible without touching other overlay files, leave the whole pair ungated and report it.
5. An item may be gated only if NO non-test code in any crate uses it. Check each candidate: search `crates/*/src` and look at
   whether each hit is inside `#[cfg(test)]`, and treat `#[cfg(windows)]` and `#[cfg(target_arch = "wasm32")]` code in
   `crates/companion-app/src` (including `backend_web.rs` and everything the preview build compiles) as product code. If product
   code uses it, it stays ungated; say so in the report.
6. Never change behavior, signatures, wire names, storage keys or golden files. Do not delete anything. Do not edit test files.

## Candidates (from the audit and from the implementers' reports; verify each one)
Audit list: `overlay::{jungle_route, jungler, augments, panels, timeline}::dispatch`, `trends::TrendsController`,
`build::BuildStore` and `check_*`, `layout::flat_apply`/`FlatLayout`, `minimap::project_world`/`world_size`/`MAP11_WORLD_SIZE`,
`draft_board::script`, `live_board::script`, `OverlayControl::dispose`, `ActionKind::command`, `LiveWrite::command`, the test
projections of the overlay-card registry.

### From report W1-core-models.md
All of these are used only by integration tests (`crates/companion-core/tests/*`, outside owned paths) or by another crate's tests, so gating/deleting them here would break those tests; they need a shared test-support feature (or moving the harnesses) instead:

- DC-core-models-terra:F1 / DC-core-models-kimi-p1:F2: `BuildData::parse`, `BuildStore`, `check_container`/`check_build`/`check_*`, `BuildStore::builds_raw` (build.rs) — used by core/tests/build.rs (incl. builds_raw at tests/build.rs:277). `MAYHEM_VISIBLE_CARDS` (champs_model.rs:1113) — used by core/tests/champs_model_rules.rs:957/962 (also DC-core-models-muse:F9, E3-TEST).
- DC-core-cards-kimi-p1:F2 / DC-core-cards-muse:F4: `draft::live_matchup::key` (draft/live_matchup.rs:210) — used only by core/tests/draft.rs:99-100 (golden dispatcher).
- Script/oracle harness modules (DUP-cross-crate-sol-p3:F9, DC-core-cards-terra:F1, DUP-core-a-terra:F7, FE-core-views-terra:F2, DC-core-cards-kimi-p1:F1, DC-core-cards-muse:F6, DC-core-cards-muse:F9, Q-core-muse:F4, DUP-cross-crate-muse-p3:F11, DUP-core-a-muse:F5, FE-core-views-muse:F3, DC-core-cards-kimi-p2:F1): `draft_board::script` and `live_board::script` (incl. `result_of`/`wait_result`/`take()`) — used cross-crate by companion-app/tests/live_*_ssr.rs and core/tests/draft_board.rs. Move behind a test-support feature; do not delete.
- DC-core-rest-kimi-p1:F6 / DC-core-rest-terra:F1 / DC-core-rest-muse:F5: `profile::pool_matches` (profile.rs:760) — used only by core/tests/profile.rs:861.
- DC-core-rest-kimi-p2:F2 / DC-core-rest-muse:F6: `sidebar::recap_model` (profile_overview/sidebar.rs:247) — used only by core/tests/profile_overview.rs:537/572/583/596. Product uses `recap_model_of_rows`.
- DC-core-models-terra:F2 / DC-core-models-terra:F3 / DC-core-models-kimi-p2:F1 / DC-core-models-muse:F1: `TrendsController`, `default_context`, `game_length_label` (trends.rs) — used only by core/tests/profile.rs (TrendsController:234, game_length_label:318/368/1093-1096).
- DC-core-models-terra:F5: `POINT_HOVER_RADIUS` (trends/chart.rs:28) — used only by core/tests/trends_view.rs:16/274.
- DC-core-models-kimi-p3:F3: `TrendsPage::restore`, `TrendsPage::context`, `TrendsPage::seq` (trends/page.rs) — used by core/tests/trends_view.rs:420 and companion-app/src/champs/trends/remount_tests.rs (context/seq). Product uses `restore_in_page`.
- DC-core-models-muse:F9 (MAYHEM part): see first bullet.

### From report W1-core-overlay.md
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

### From report W1-core-rest.md
All of these are used only by integration tests (or, for `next_gesture`, already gated by this ticket) and need a central test-support feature (e.g. `#[cfg(any(test, feature = "test-support"))]` plus `#[doc(hidden)]`) before they can leave the production API; none can be `#[cfg(test)]`-gated from this ticket because integration tests link the non-test library:

- `Assets::ability_icon_url` (`assets_url.rs:275`) — `crates/companion-core/tests/assets_url.rs:155`.
- `i18n::key_count` and `Dictionary::len` (`i18n.rs`) — `crates/companion-core/tests/i18n.rs:84,108`.
- `layout::flat_apply` / `layout::FlatLayout` (`layout.rs:49–84`) — `crates/companion-core/tests/profile.rs:601,679`.
- `minimap::project_world`, `minimap::world_size`, `minimap::MAP11_WORLD_SIZE`, `minimap::OPGG_ARAM_HEAL_ANCHORS_280` (`minimap.rs`) — `crates/companion-core/tests/minimap.rs:12,64,306,718–729`.
- `pet::grass_after` (`pet.rs`) — `crates/companion-core/tests/pet.rs:224–225` (plus the app-side re-export under "Needs another area"); `pet::second_offer`, `pet::hour_override`, `pet::anim_restored_keeps_reduce` are reached from `companion-app` tests via its re-exports.
- `prefs::keys::rec_elem`, `PrefStore::set_bool`, `PrefStore::set_json` (`prefs.rs`) — `crates/companion-core/tests/prefs.rs:236,266,365,387`. (`set_bool`/`set_json` are thin wrappers over the production `set_item`; the test could be rewritten to `set_item`, but the test file is outside this ticket's paths.)
- `prefs::LoadingCalibration` and `prefs::RelicTrackerSettings` (`prefs.rs`) — `crates/companion-core/tests/prefs.rs:381–413`; both are also storage-schema documentation, so keep them even with a feature (see Skipped).

## Report
Write `.scratch/cleanup-audit/reports/W2-B.md` and repeat a short summary as your final answer: every gated item (path, symbol),
every candidate left ungated with the product user that keeps it, the manifest lines added per crate, an estimate of lines now
excluded from the product build, and the commands the orchestrator should run (both the feature-less product build and the
all-features test build).
Rules: only the owned paths; no builds, tests, linters, formatters or writing git commands; do your own searches; do not spawn
other agents; English comments that explain why; no ticket ids in code.
