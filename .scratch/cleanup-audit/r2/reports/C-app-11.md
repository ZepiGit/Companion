# C-app-11 report

Verdicts for all 151 findings are in `.scratch/cleanup-audit/r2/verdicts/C-app-11.tsv`
(23 DONE, 73 DUP, 20 CROSS, 20 NOCHANGE, 7 FALSE, 5 RULE, 3 BUG). Only owned paths were edited:
`profile/web_hooks.rs`, `remount.rs`, `router.rs`, `settings/app.rs`, `settings/appearance.rs`,
`settings/backup.rs`, `settings/hook.rs`, `settings/mod.rs`, `settings/overlay/card.rs`,
`settings/overlay/fullscreen.rs`. `settings/log.rs`, `settings/overlay/calibration.rs` and
`settings/overlay/events.rs` needed no edit.

## Done

- `profile/web_hooks.rs` — removed `window.profileView` publishing (install script + publish effect,
  incl. the now-unused view match). Proof: repo-wide grep for `profileView` finds no executable
  reader — `tests/preview/profile-repair.spec.js:40` only *assigns* it, `docs/reference/TESTING_STRATEGY.md`
  is prose. The module doc no longer lists it as a spec-read global. (#1, #4)
- `profile/web_hooks.rs` — extracted `eval_detached(String)` for the two fire-and-forget eval spawns
  (publish effect, background answer); the install hook keeps its recv-channel spawn. (#2)
- `remount.rs` — `Remount` narrowed `pub` → `pub(crate)` (only crate-internal callers; no `tests/`
  integration use) and dropped the unused `Clone + PartialEq` bounds (body needs only `ToString`;
  widening cannot break callers). (#8, #10, #14, #15)
- `remount.rs` — renamed test `the_epoch_may_be_any_printable_value_and_the_same_value_is_no_rebuild`
  → `a_string_epoch_rebuilds_only_on_a_new_value` (body exercises two `&'static str` values; no
  doc/spec references the old name). (#11, #13)
- `router.rs` — deleted the dead `#[cfg(not(wasm32))]` `install_document_shortcuts` stub. Proof: the
  only import (`app.rs:10`) and call (`app.rs:137`) are both `#[cfg(target_arch = "wasm32")]`. (#17–#20)
- `router.rs` — narrowed `TabRail`, `TabPanels`, `install_document_shortcuts` to `pub(crate)`
  (callers: `app.rs` and src-internal tests only). (#41, #42; onboarding part of #43 is CROSS)
- `router.rs` — rail roving focus now calls `crate::champs::focus_selector` with the identical
  selector string (`.tab[data-tab="{name}"]`); same target element, same spawn-await eval, selector
  now JSON-escaped by the helper. (#31)
- `router.rs` — extracted `RailSvg` shell component for the four rail tab icons
  (Live/Recs/Builds/Settings); svg attributes byte-identical, shapes unchanged.
  `ProfileChipAvatar`'s fallback svg intentionally kept inline (extra `class`, no `aria-hidden`). (#35, #37)
- `router.rs` / `settings/mod.rs` — fixed stale comments: TabPanels doc no longer says a surface
  lands "once that exists"; TabPanel comment no longer claims empty hulls (all five render their
  surface); settings header no longer calls the Overlay section a hull. `ui/*.js` provenance
  citations retained (rule 3). (#21–#24, #40, #86)
- `settings/app.rs` — narrowed `ConfigGate`, `use_config_gate`, `start_config_action` to
  `pub(crate)` and `BUILD_NUMBER` to private (only used in this file). `VERSION` stays `pub`
  (`tests/settings_ssr.rs:359`) and `CANONICAL_REPOSITORY_URL` stays `pub`
  (`tests/desktop_shell.rs:299`). (#54, #55)
- `settings/app.rs` + `settings/mod.rs` — removed redundant `CardCtx.autostart_available` field
  (both construction sites always set `AUTOSTART_AVAILABLE`); `app::card_texts` reads the const.
  (`StartupCard`'s own `autostart_available` prop is untouched — tests drive both values.) (#97)
- `settings/mod.rs` — deleted unused `impl Default for SettingsSignals`. Proof: zero
  `SettingsSignals::default()`/bound references repo-wide; every provider/test uses `::new`. (#99, #103)
- `settings/mod.rs` — added `pub(crate) fn js_string_literal(&str)` and replaced the repeated
  `serde_json::to_string(...).expect("a string serializes")` idiom in `browser_confirm`,
  `browser_alert`, `focus_element`, `set_checked`; `settings/backup.rs` `download()` (content +
  filename) and `overlay/card.rs` `hand_focus_back` (both ids) now call it. Output bytes identical
  (same serde call, same expect). Core's `js_string` is JS-value semantics (`Value` → string), not
  JSON quoting, so it is not a substitute. (#77, #91, #96, #98, #131-part)
- `settings/mod.rs` — narrowed crate-internal helpers to `pub(crate)`: `join_card_text`,
  `browser_confirm`, `browser_alert`, `focus_element`, `set_checked`, `Card`, `hidden_at`,
  `AUTOSTART_AVAILABLE`; `pub mod hook` → `pub(crate) mod hook`. Proof: no `tests/*.rs` references
  any of these (verified by grep); all callers are crate-internal. `text`, `SettingsSignals`,
  `CardCtx`, `SettingsTab` stay `pub` (integration tests use them). (#104-part, #105-part)
- `settings/hook.rs` + `settings/mod.rs` — `use_storage_hook` is now `#[cfg(target_arch = "wasm32")]`
  only and its sole call site is cfg-gated; the desktop `let _ = state;` no-op branch is gone.
  Imports cfg-gated likewise so non-wasm builds stay warning-free. (#79, #81)
- `settings/hook.rs` — removed dead `window.__companionWriteInstalled = true;`. Proof: repo-wide
  grep finds no reader anywhere (src, tests, tools). (#80)
- `settings/appearance.rs` — `pet_switch` takes a typed setter `fn(&mut pet::Settings, bool)`
  instead of dispatching on a string key; all seven call sites pass non-capturing closures
  (bubbles/e1/e4/e5/e6/horizon bools, reduce on/off string). The `_ => {}` unknown-key arm is gone.
  (#57, #73-part)
- `settings/overlay/card.rs` — removed dead `close_details` clone and its `let _ = &close_details;`
  no-op in the Escape handler, and the thrown-away `state.overlay.facts()` read + `let _ = facts;`
  in `AramHealDetails`. Reactivity proof: in the bound branch `read_overlay_with` (overlay/mod.rs)
  already reads `facts()` for every reader; in the unbound branch the rendered values are constants,
  so the extra subscription changed nothing observable. (#118–#119, #121–#129, #136)
- `settings/overlay/card.rs` + `settings/overlay/fullscreen.rs` — extracted
  `pub(crate) fn PreviewFigure(kind, caption_id, caption_key, lang)` (illustration + figcaption);
  `OverlayCard` and `FullscreenCard` both render it. Markup byte-identical (same class, aria,
  spans, separator). (#133, #132-part)
- `settings/overlay/fullscreen.rs` — proxy/action pairing written out explicitly as
  `[(FULLSCREEN.proxies[0], Check), (proxies[1], Apply), (proxies[2], Restore)]` instead of zipping
  the registry with a parallel `actions` array; inlined the single-caller 8-parameter `proxy_button`
  into the loop and deleted it (button markup/attrs/click identical). (#149, #150, #151)

## Deleted tests

None. One test was renamed (not deleted): `the_epoch_may_be_any_printable_value_and_the_same_value_is_no_rebuild`
→ `a_string_epoch_rebuilds_only_on_a_new_value` in `remount.rs` (#11); its body is unchanged.

## Cross

- **#9 CLAUDE.md:172-173** — correctly names only `pet.rs` `machine_script` as the eval-script
  constant home; `remount.rs` holds no script and `image.rs` holds only an inline eval format
  (`image.rs:269`). Edit CLAUDE.md (not owned).
- **#16/#26/#28/#33/#36 TAB_META vs MAIN_TABS** — add label-key/title metadata to `TabId` in
  `companion-core::shell` (e.g. `TabId::label_key()`/`title()`), rebuild `TAB_META` from
  `MAIN_TABS` in router.rs, delete the duplicated enumeration. Core not owned.
- **#27/#29 profile-icon pair** — add `Assets::profile_icon_pair(id) -> (Option<String>, Option<String>)`
  in `companion-core/src/assets_url.rs` (next to `profile_icon_url`/`profile_icon_fallback_url`) and
  call it from `router.rs`, `profile/accounts.rs`, `profile/identity.rs`, `profile/teammates.rs`.
  Core + three profile files not owned.
- **#43 onboarding visibility** — narrow crate-internal `pub` items in `onboarding.rs` to
  `pub(crate)` there (router items done under #41). File not owned.
- **#48/#49 repository URL** — add one canonical constant in companion-core (e.g.
  `companion_core::shell::REPOSITORY_URL = "https://github.com/ZepiGit/Companion/"`), use it in
  `settings/app.rs` (`CANONICAL_REPOSITORY_URL`) and derive backend `updates.rs` `REPO` from it.
  Core/backend not owned; note the anchor `REPOSITORY_URL` (old name) is pinned by
  `settings_ssr.rs:349` and must stay.
- **#50 build number** — add `pub const BUILD_NUMBER: Option<&str> = option_env!("LOLCOMPANION_BUILD_NUMBER")`
  in companion-core; use it in `settings/app.rs` and backend `updates.rs::installed_release`.
  Core/backend not owned.
- **#51/#53/#66/#67/#68 bool writes** — add `AppState::store_set_bool(key, bool)` in `state.rs`
  (delegating to `PrefStore::set_bool`, "1"/"0"), then replace hand-encodings in
  `settings/app.rs:267`, `settings/appearance.rs:65,79` and the `overlay/runtime.rs` sites
  (634/702/788). `state.rs`/`runtime.rs` not owned.
- **#56/#59–#64 pet settings JSON** — the two byte-identical serializers are
  `appearance.rs::settings_json` (production) and `pet.rs::settings_store` (`#[cfg(test)]`,
  pet.rs:764). Add `Settings::store_text` to `companion-core/src/pet.rs` `impl Settings` (or ungate
  `pet::settings_store`), delete `appearance::settings_json`, call the shared one from `store_pet`.
  Core/pet.rs not owned. See BUG #72: the shared implementation should serialize via serde_json so
  `freq`/`reduce` are escaped, keeping the current key order.
- **#74/#75 German log lines** — add i18n keys for the animation on/off log lines in all of
  `en/de/es/ko` (and `fr` if present) in `crates/companion-core/assets/i18n.json`, then log
  `text(lang, key)` at `appearance.rs:66`. Catalog not owned.
- **#84/#85/#100–#102 `CardCtx::quiet` and #104/#105 settings pub surface, #137–#139 `TIMER_ENTRY`** —
  all three are `pub` only because `tests/settings_ssr.rs`, `tests/settings_backup.rs`,
  `tests/overlay_ssr.rs` import them across the crate boundary. Central fix: add a `test-support`
  feature to `companion-app/Cargo.toml`, gate `CardCtx::quiet` (and narrow `TIMER_ENTRY` to
  `pub(crate)` under it) with `#[cfg(any(test, feature = "test-support"))]`, enable the feature via
  the app crate's self dev-dependency (as companion-core does). Manifests are never-touch here.
  Note: `settings/mod.rs` sub-items that no integration test uses were already narrowed under #41/#54.
- **#87–#90/#92/#93 focus_element duplication** — `settings/mod.rs::focus_element(id: &str)`
  (fire-and-forget eval) vs `builds/mod.rs::focus_element(id: &'static str)` (`spawn_forever` +
  awaited eval). Decide one timing contract in `builds/mod.rs` (not owned) and delete the other
  copy, or hoist a shared helper into a crate-level module both can call.
- **#106 `JunglerDetails` placement** — move the component from `calibration.rs` to a new
  `settings/overlay/jungler.rs`, declare `pub mod jungler;` in `overlay/mod.rs` (not owned) and
  repoint `card.rs` + the `live/jungle_card.rs` test import. Creating files is forbidden in this ticket.
- **#113/#114 loadscreen field list** — expose the DOM-ordered field list from core:
  `pub const LOADSCREEN_FIELDS: [&str; 5]` in `companion-core/src/overlay/loadscreen.rs` plus a
  `FieldSwitches::get(&self, field) -> bool` accessor; `calibration.rs` then builds its `fields`
  vec from `LOADSCREEN_FIELDS` instead of the hand-listed struct fields. Core not owned.
  (The parsing itself is already shared via `FieldSwitches::from_lookup` — #111 is FALSE.)
- **#115/#116 jungle slider literals** — publish the slider contract from core
  (`pub const LOST_AFTER_SLIDER_MIN/MAX/STEP/DEFAULT` in `companion-core/src/overlay_cards/jungle.rs`,
  where the private `LOST_AFTER_MIN/MAX = 10/30` already live; do not confuse with
  `overlay/jungler.rs` accept-range max 300) and use them for the range input + `"15"` fallbacks in
  `calibration.rs`. Core not owned.
- **#141–#143 `Facts.ticks`** — write-only counter: defined/initialized in
  `settings/overlay/runtime.rs:42,62` (not owned), incremented in `events.rs:52` (owned).
  Delete field + initializer in runtime.rs and the increment in events.rs. Caution: `Facts`
  derives `PartialEq`/`Debug`; repo grep found no `Facts` equality/hash/serialization use, but
  re-verify before deleting.
- **#144 epoch-ms clocks** — sync clocks are duplicated as `profile::now_ms() -> i64`
  (profile/mod.rs) and `builds::wall_clock_ms() -> u64` (builds/mod.rs, behind
  `static_data::SystemClock`); the async JS `builds::now_ms()` (page `Date.now()`) is a different
  clock and must stay. Unify the sync pair behind one `pub(crate)` helper in
  profile/builds (not owned); `events.rs` already calls `profile::now_ms`.
- **#145/#146/#147 `live_context` parsing** — `events.rs` derives `layout_key` from a strict serde
  `minimap::Live` (`from_value(live.clone())`) but reads the client rect leniently by hand.
  Proper fix centrally: add `LiveContext::from_live(&Value)` in companion-core
  `overlay_cards::jungle` built on the lenient `geometry_live` view (minimap_layer.rs, currently
  crate-private) and call it from events.rs. Do not simply reuse the deserialized `Live` rect:
  the manual parse succeeds where strict deserialization fails (e.g. missing/non-bool
  `flipMinimap`), so that would change behavior (#146 RULE). The `.clone()` cannot be avoided with
  borrow-deserialization because companion-app has no direct `serde` dependency (#147 RULE).

## Bugs

- **#38/#39 — dangling `aria-labelledby` on tab panels** (`router.rs`): `TabPanel` renders
  `aria-labelledby="tab-{name}-btn"`, but `TabButton` renders no `id` attribute at all (only
  `data-tab`). Trigger: opening any of the five tabs; effect: the tabpanel's accessible name
  cannot be computed (axe/screen readers report a missing referenced element). Fix (behavior
  change, not done here): give the rail buttons `id="tab-{name}-btn"`.
- **#69/#70/#71 — pet card is outside the Appearance search index** (`appearance.rs`):
  `card_texts` returns exactly one entry (motion card), `filter_cards` therefore yields a
  one-element `hidden` vec, and the pet card's `hidden_at(&hidden, 1)` is always `false`.
  Trigger: any non-empty settings search — searching "pet"/"bubbles" never hits the pet card, the
  pet card stays visible even when nothing matches, and the match count (`1 von 1`) excludes it.
  Fix (not done here): append the pet card's texts as the second `card_texts` entry in
  `appearance.rs` (and extend `the_search_text_of_every_card_is_what_the_card_renders` accordingly).
- **#72 — unescaped pet-settings JSON** (`appearance.rs::settings_json`): `freq` and `reduce` are
  interpolated raw into a hand-built JSON string. `Settings::read` accepts any string for them, so
  a stored/imported `petSettings_v1` with a quote or backslash in `freq` produces invalid JSON on
  the next pet toggle; the following `read()` then fails to parse and silently resets all pet
  settings to defaults. Trigger: imported/backup-restored pet settings with crafted `freq`, then
  any pet switch toggle. Fix (not done here): serialize with serde_json (see Cross #56 — keep the
  current key order and byte form for well-formed values).

## Checks for the orchestrator

No builds/tests/formatters were run (per ticket). Suggested gates:

1. `cargo fmt --all -- --check` in root workspace and in `crates/companion-app`
   (watch the new multi-line `PreviewFigure` signature and `pet_switch` call sites).
2. Root workspace: `cargo clippy --all-targets --all-features -- -D warnings` + `cargo test --workspace`
   (core `FieldSwitches` untouched; `install_document_shortcuts` stub deletion affects the
   desktop/non-wasm build of companion-app only via its own workspace).
3. App workspace (`crates/companion-app`): `cargo clippy --all-targets --all-features -- -D warnings`
   and `cargo test` — especially `settings_ssr` (card texts incl. removed
   `CardCtx.autostart_available`, `app::VERSION`/href pins), `overlay_ssr` (`TIMER_ENTRY` unchanged,
   PreviewFigure/fullscreen proxy markup), `overlay_card_disclosure`, `desktop_shell`
   (`CANONICAL_REPOSITORY_URL`), `remount` unit tests (renamed test), and the SSR rail-icon checks
   in `tests/ssr.rs` (RailSvg change is markup-identical).
4. wasm/target check: `npm run next:build` (or at minimum a wasm `cargo check` of companion-app)
   — the wasm-only `use_storage_hook`/hook cfg-gating, `install_document_shortcuts` visibility and
   the deleted non-wasm stub are the risky cfg surfaces; also confirm the desktop (non-wasm) build
   compiles without the stub and without unused-import warnings from `hook.rs`.
5. `npm run verify` (preview suite): profile specs (`profile.spec.js` reads `displayedProfileData`;
   `profile-repair.spec.js` only assigns `profileView`), shell specs (rail focus/roving tabindex
   now via `champs::focus_selector`), settings specs (search counts unchanged — pet card still
   unindexed, see Bug #69), overlay settings specs (fullscreen proxy buttons, preview figures).
6. Grep sanity after the run: `profileView` only in specs/docs prose, `__companionWriteInstalled`
   gone, `SettingsSignals::default` absent, `CardCtx.autostart_available` absent.