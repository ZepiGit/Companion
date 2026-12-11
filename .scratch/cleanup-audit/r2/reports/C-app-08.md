# C-app-08 report

## Done

- `crates/companion-app/src/main.rs` — `WINDOW_ICON_BYTES` (findings 3): one
  `#[cfg(windows)] const WINDOW_ICON_BYTES: &[u8] = include_bytes!("../icons/128x128.png")`
  now feeds both the window config icon and the taskbar icon; the two identical
  `include_bytes!` sites are gone. Same bytes, same expect messages.
- `crates/companion-app/src/onboarding.rs` — `OnboardingGate::provide_gate` (18):
  struct and function narrowed to `pub(crate)`, return value dropped (`let _ = use_context_provider(...)`).
  Proof: sole caller `app.rs:108` discards the value; repo-wide grep for
  `OnboardingGate|provide_gate` outside this file shows only that call (integration
  tests use `OnboardingDialog`, which stays `pub`).
- `crates/companion-app/src/pet.rs` — wrapper deletions (19, 20, 21, 53, 62, 84, 87):
  - deleted `#[cfg(test)] pub use pet::{anim_restored_keeps_reduce, grass_after, hour_override}`;
  - deleted `presentation()` (was `pet::drawing` pass-through) and
    `meals_after_two_offers()` (was `pet::second_offer(10.0, last, 0, 1)`); the two
    tests now call `pet::drawing(...)` / `pet::second_offer(10.0, 0.0, 0, 1)` with
    identical arguments and keep every assertion;
  - deleted the `pose_along(path, steps, off)` cfg(test) wrapper that built a dummy
    200x80 grid; its two call sites in `the_sprite_follows_astar_and_skips_an_unchanged_transform`
    now call `pet::pose_along(&grid, &path, ...)` with the grid that test already builds
    (200x80, same as the wrapper's);
  - deleted `frame_keyed()` (pure `frame_posed(pose, key, Face::Left)` pass-through);
    `frame_at`, the walk tick in `PetHost` and four test sites call
    `frame_posed(..., pet::Face::Left)` directly - identical `Frame` output by construction;
  - deleted the test-local `cell_of` helper: its sole call site now uses
    `pet::cell_of(&grid, x, y).expect(...)` (same index for the in-bounds centre,
    bounds-checked). `settings_store` remains as a private `#[cfg(test)]` fn
    (its byte-duplication with `settings_json` is finding 47, CROSS).
- `crates/companion-app/src/pet.rs` — dead JS surface (31, 33, 34, 39):
  - removed `LoLPet.measure` (`window.__companionPetMeasured` is assigned nowhere
    in the repo - grep zero - so it always returned `{hard: [], walk: []}`) and
    `LoLPet.refresh` (zero callers; grep `LoLPet.refresh`/`LoLPet.measure` zero in
    `src`, `tests`, `tools`); the two pinning tests were updated in place
    (`the_hook_exposes_the_fields_the_spec_reads` list without the two names;
    `a_match_start_never_writes_the_bond` now delimits the setMatchActive body at
    `regrow,` - no assertion was dropped beyond the removed fields);
  - removed the never-assigned JS fallback variables `x/y/op/hard/walkable`
    (declared once, only read as `??` fallbacks in `state()`); the fallbacks are
    now the literals 34/40/1/0/0 they always evaluated to;
  - removed the two `dataset.pethour` lines in `applyMode` (written, never read -
    grep for `pethour` finds only the URL params in specs and core `hour_override`).
- `crates/companion-app/src/pet.rs` — markup/comment (40, 71): removed the
  `pet-grass-target` class from the grass button (repo-wide grep: its only mention
  was the set site; CSS targets `.pet-target`) and removed "Ticket 63" from the
  `/ui/pet.js` seeding comment.
- `crates/companion-app/src/pet.rs` — visibility sweep (76-78, 82, 94-98):
  `Frame`, `Obstacle`, `Measured` (+`read`), `PageTick` (+fields/`read`/`free`),
  `measure_into`, `rendered`, `walks`, `MEASURE_SCRIPT`, `walk_for`,
  `stretch_bound`, `frame_at`/`frame_posed`, `presence_frame`,
  `hook_script`/`hook_script_native`, `StoreMessage`, `NOTICE_KEYS`,
  `store_message` narrowed from `pub` to private; `PetHost` to `pub(crate)`.
  Proof: repo-wide grep for `crate::pet`/`companion_app::pet`/`pet::<Name>` outside
  `pet.rs` finds only `PetHost` in `app.rs:251` (same crate); in-file tests are a
  child module and keep access to private items. No integration test references
  these items. Robots: `IN_TARGET` was already private at audit time.
- `crates/companion-app/src/profile/accounts.rs` — recent accounts (102, 105):
  the `cached_at != 0` sentinel filter now runs once into `cached_stamps`;
  `use_date_labels` still receives the stamps in order, and each row's meta is
  built in that same order (`stamp_index` over `cached_stamps`, zipped with
  `recents`), replacing the per-row `stamps.iter().position(...)` search. A label
  depends only on its timestamp, so duplicate timestamps keep identical text.
- `crates/companion-app/src/profile/accounts.rs` + `collection_ssr_tests.rs` —
  canonical `replace_tokens` (101): both files now import
  `companion_core::champs_model::replace_tokens` (the `&str`-value canonical) and
  pass `&date`/`&name`/`"Jinx"`; the `profile_overview::replace_tokens` wrapper is
  a pure delegation to it (verified in core `profile_overview/mod.rs:109-115`),
  so output is identical. The wrapper's remaining core-internal callers are
  listed under Cross.
- `crates/companion-app/src/profile/accounts.rs` — visibility (107, 110):
  `use_date_labels` narrowed to a private fn (only this file calls it, twice);
  components `Favorites`, `FavoriteToggle`, `RecentAccounts`, `BackRow`,
  `CacheNotice`, `Welcome` narrowed to `pub(crate)` (callers are in-crate:
  `profile/mod.rs`, `profile/identity.rs`, `profile/search.rs`; grep zero in
  `tests/`). `crates/companion-app/src/profile/collection.rs`: `CollectionTab`
  narrowed to `pub(crate)` (caller `profile/mod.rs:438` only);
  `CollectionPage` was already `pub(super)`.
- `crates/companion-app/src/profile/collection.rs` — phase cards + tr (143, 146):
  new `PhaseStateCard` component renders the three identical Loading/Unavailable/
  Empty `StateCard`s (same title key, kind/body per phase); the two `Content`
  cards keep their distinct action/extra-class props. `CollectionPage` now passes
  its existing outer `t` closure to `Env` instead of defining a second identical
  `tr` closure. The `Content` reset `Callback::new(move |()| reset.call(()))`
  wrapper was kept (typed delegation; not proven mergeable without a compile).
- `crates/companion-app/src/profile/chain_tests.rs` — test scaffolding (114, 115, 126):
  - `poll_pending(Box::pin(future))` helper replaces the five copies of
    pin + `Context::from_waker(Waker::noop())` + `poll(...).is_pending()`; the
    helper asserts the same pending outcome (generic message text only);
  - `details_script()` returns the quiet four-answer Script; the five hand-built
    four-command scripts now call it and override the one answer they vary
    (`Script::answer` inserts/replaces - verified in `test_support.rs:42-45`, so
    overrides are behavior-identical). `stale_details_never_apply` keeps its
    hand-built parked script;
  - `stale_details_never_apply`: `get_rank_history` answers trimmed 4 -> 2
    (one `load_details` pops solo+flex = 2 answers; the second details load in
    that test is never run, so two answers were never popped - Script pops on
    invoke, `test_support.rs:57-76`).
- `crates/companion-app/src/profile/collection_ssr_tests.rs` — seeds/label/wrapper/
  placeholder (150, 168, 169, 171):
  - new `seed(data, answer, prepare, assets)` constructor replaces all 13
    `Seed { ... }` literals with identical field values;
  - the dead `label` variable in `every_data_i18n_attribute...` removed (it was
    bound per iteration and discarded with `let _ = label;`); same three seeds,
    same assertions;
  - `ready_page_with` inlined into its only caller `late_catalog_page` and deleted;
  - placeholder assertion now pins `placeholder="Search collection…"`
    (`profile.col.search.generic` in En, via the file's own `t()`+`escaped()`)
    instead of `contains("Search by name or ID…") || contains("placeholder")`
    (the second disjunct was true for every input element; the first text exists
    in no shipped catalog - verified against `i18n.json`).

## Deleted tests

none — no test was deleted, skipped or weakened. Two tests were repointed to
the canonical core functions they already exercised through cfg(test) wrappers
(`settings_write_the_store_and_change_the_drawing`,
`grass_regrows_while_visible_and_the_cooldown_keeps_the_tuft`) with every
assertion kept, and the LoLPet field-list test lost only the two dead field
names (`measure`, `refresh`) together with the fields themselves.

## Cross

- #1 `live/mod.rs` CardAction callback bracket (also `live/board/mod.rs:909`,
  `live/customize.rs:29`): add `pub(crate) fn card_action_callback(state: &AppState) -> Callback<CardAction>`
  in `crates/companion-app/src/live/board/mod.rs` next to `LiveBoardHandle::act`
  (it already owns the `Callback::new(move |action| state.board.act(&state, action))`
  idiom), then call it from all three sites and delete the local brackets.
- #2 wide strings: add a shared `wide(&str) -> Vec<u16>` helper outside the binary
  (e.g. `desktop/host.rs` as `pub(crate)`, or the win layer) and replace the five
  `encode_utf16().chain(once(0))` sites: `main.rs` boot failure, `desktop/host.rs:397,474,550`.
- #4 tray labels: add `tray.show`/`tray.quit` keys to
  `crates/companion-app/assets/i18n.json` is impossible (catalog lives in
  `companion-core/assets/i18n.json`, all four languages) - add keys there, then in
  `Shell` (`main.rs`) read the stored `uiLang_v1` before building the tray menu
  (state is created after the tray hook today) and use `i18n_ctx::tr`. This is a
  visible text change - central decision.
- #7/#9/#10 trap bridges: `live/draft/bridges.rs::use_bridge(slot, body: &'static str, handle)`
  already serves champs/builds/board bridges. Onboarding and lightbox keep own
  scripts only because their bodies splice a runtime table (`TRAP_JSON`/`KEYS_JSON`).
  Change `use_bridge` to accept an owned `String` body (callers at
  `champs/escape.rs:81`, `builds/escape.rs:89`, `live/board/bridges.rs:159`,
  `live/draft/bridges.rs` pass `.to_owned()`), then rewrite onboarding's
  `run_trap_bridge`/`TRAP_RELEASE_SCRIPT`/`use_future`+`use_drop` as one
  `use_bridge("__companionOnboardingTrap", body, |msg| if asks_to_close(msg) { on_close.call(()) })`
  and lightbox's likewise (its listener needs `capture: true` inside the body and
  a `Value::String("close")` check - both expressible in the body/handle).
- #11 onboarding selects: extract the language/region `<select>` markup into a
  shared component in `settings/app.rs` (owner of the settings cards) and reuse it
  in `onboarding.rs` with the onboarding ids/aria props; the two markups differ in
  ids, headings and aria-labelledby today.
- #25/#41/#42/#44/#46-51 `settings_store` vs `settings_json`:
  `pet.rs` `settings_store` (now private cfg(test)) and
  `settings/appearance.rs:204` `settings_json` (private, production) are
  byte-identical format strings. Make one canonical: e.g. change
  `appearance.rs::settings_json` to `pub(crate)` (or add the fn to a shared module),
  delete `pet.rs::settings_store`, and repoint the one test
  (`settings_write_the_store_and_change_the_drawing`) at the canonical fn. Until
  then the test pins a copy, not the production writer.
- #55 `tag()` helper: pet.rs unit tests and `tests/champs_detail_ssr.rs:73`
  (integration crate) cannot share a helper today; add it to the app crate's
  shared `tests/common/` and re-export for unit tests via a `#[cfg(test)]` module,
  or duplicate intentionally - needs the integration test file (non-owned).
- #99 icon URL pair: add `Assets::profile_icon_pair` in
  `companion-core/src/assets_url.rs` next to `profile_icon_url` (:358) /
  `profile_icon_fallback_url` (:369); call sites `accounts.rs` RecentAccounts,
  `profile/teammates.rs:41`, `router.rs:224`.
- #100/#103/#104 identity mapping: in `companion-core/src/profile_overview/accounts.rs`
  add `impl From<&FavoriteAccount> for AccountIdentity` (puuid Some, level None)
  and `impl From<&OwnAccount> for AccountIdentity` (with level); then delete
  `identity_of_favorite` (accounts.rs:58) and `own_identity` (`profile/state.rs:269`)
  and call `.into()`/`from(...)`. Orphan rules forbid the impl in the app crate.
- #101 remainder: delete `profile_overview::replace_tokens`
  (`companion-core/src/profile_overview/mod.rs:109`) once its core-internal
  callers (`profile_collection/view.rs`, `lightbox.rs`, `profile_history/*`,
  `profile_overview/{sidebar,lp_chart}.rs`, `profile_pool.rs`, tests) pass
  `&str` values to `champs_model::replace_tokens`. Owned app callers are done.
- #108 FavoriteToggle: add `is_favorite_puuid(store: &impl StringRead, puuid: &str) -> bool`
  in core `profile_overview/accounts.rs` next to `is_favorite` (parse once,
  membership by puuid), then `favorite_toggle` calls it instead of
  `is_favorite(&favorite_accounts(...), &puuid)`.
- #109/#111/#112/#113 `collection_state.rs` (non-owned): `cached()` (:162),
  `FetchKey` (:37), `Finished` (:355), `Answer::Failed(String)` (:58) ->
  `pub(crate)` where only in-crate `collection_tests.rs` uses them (grep:
  `cached`/`FetchKey::new` only there and in this file); the `Failed` payload is
  matched unread at :368 - drop the payload or keep it deliberately as
  diagnostic data (central call, it is part of the enum's construction in `Answer::of`).
- #133 sleep helpers: `champs/mod.rs:496 sleep_ms(u32)` delegate to
  `image.rs:268 sleep_ms(u64)` (`sleep_ms(ms as u64).await`); pet.rs `pause`
  stays separate (returns the channel-alive bool the retry cap needs).
- #140 `fresh_assets`: add `pub(crate) fn peek_assets(live: &AssetsMemo) -> Rc<Assets>`
  beside the type alias in `profile/mod.rs:90`; replace `fresh_assets`
  (collection.rs:68), the `use_hook` copy at `profile/mod.rs:105` and `pool.rs:207`.
- #154/#158 golden loader: add `pub(super) fn golden(source: &str, id: &str) -> Value`
  (whole case) to `profile/test_support.rs` (non-owned) and delete the copies in
  `collection_ssr_tests.rs:37`, `history/ssr_tests.rs:35` (returns `["result"]`),
  `history/chain_tests.rs:25` (`["result"]`) and `:37 golden_args` (`["args"][1]`) -
  adapt those return-site projections at the callers.
- #162/#164/#166 test helpers: move `switch_language`, `card_of`, `picker_of`
  into `profile/test_support.rs` (non-owned) with an explicit `run_effects: bool`
  parameter - lifecycle's `switch_language` runs effects after the update
  (`lifecycle_tests.rs:141-154`), collection's does not; `card_of` there goes
  through a `between()` helper. Preserve both behaviours via the flag.

## Bugs

none verified in this shard. Two candidates were checked and are guarded:
the pet touch Enter double-path (shell keydown offer + native button click)
cannot double-act because `offer()` stamps `lastTouch` before its first await
and the click path re-enters through the `TOUCH_COOLDOWN` check; and the
measure-pass `hard` count is computed once per executed path because the
`Place::Off` branch returns before the bottom computation. Duplicate-timestamp
recent accounts keep identical labels under the new order-based alignment
(a label is a pure function of its timestamp).

## Checks for the orchestrator

- App workspace (the edited crate has its own workspace):
  `cd crates/companion-app && cargo fmt --all && cargo clippy --all-targets --all-features -- -D warnings && cargo test`
  - watch especially: `pet.rs` visibility sweep + wrapper deletions
    (frame_posed repoints, cfg(test) core calls `pet::anim_restored_keeps_reduce`
    needs the app dev-dependency `test-support` feature as before),
    `pub(crate)` components (`PetHost`, accounts components, `CollectionTab`,
    onboarding `provide_gate` returning `()`), and the `PhaseStateCard` component.
- Root workspace: `cargo fmt --all -- --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test --workspace`
  (guards the `champs_model::replace_tokens` call-site changes and core untouched claims).
- Preview/JS surface: `npm test` (node contracts) and the pet Playwright specs
  (`tests/preview/next/pet-measure.spec.js`, `pet-bond-store.spec.js`, `pet-life.spec.js`,
  `pet-notice.spec.js`) via `npm run verify` or at least `npm run test:next` filtered
  to pet - the JS machine lost `LoLPet.measure`/`LoLPet.refresh`, the `dataset.pethour`
  write and the `x/y/op/hard/walkable` fallbacks (inlined literals), and the grass
  button lost the `pet-grass-target` class; repo-wide grep found zero spec callers,
  but the specs are the proof.
- Windows-only code paths (`main.rs` icon const, tray labels untouched):
  `scripts/gates.sh win` (windows-gnu clippy, both workspaces) covers the
  `#[cfg(windows)]` main.rs changes that the wasm build cannot see.
- Settings SSR suite (`crates/companion-app/tests/settings_ssr.rs` renders
  `OnboardingDialog`, unchanged) and the collection SSR tests (seed constructor,
  placeholder assertion) run inside the app-workspace `cargo test` above.
