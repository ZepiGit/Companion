# W1-app-live-profile — Report

Owned paths only: `crates/companion-app/src/live/**`, `crates/companion-app/src/profile/**`.
Totals: 24 files, ~209 insertions / ~222 deletions (git diff against HEAD, this ticket's paths only).
No builds/tests were run (per ticket rules); every claim below was re-verified by grep across
all crates, `tests/`, `tools/`, `scripts/` at the current tree state.

## Done

- `QAPP-001` [EXPLICIT] — `live/board/mod.rs`, `live/draft/mod.rs`: `Inputs.assets` is now
  `Rc<Assets>` from the existing `StaticData::assets()` accessor instead of a fresh
  `StaticDataState::assets()` clone every tick. `Rc::make_mut` applies the
  `asset_version(state)` override only when it differs from the cached `item_version`, so the
  rendered `Assets` are identical in every state (including the `latest_patch` fallback and the
  empty-string case in `asset_version_of`). `env()` passes `&*self.assets`. ~+14/−8 lines.
- `DUP-app-b-muse:F4`, `DC-app-live-muse:F6`, `FE-app-live-muse:F5` (language-switch part) —
  `live/mod.rs` gains `pub(crate) use_language_changed(state, on_change)` (the memo + last-value
  cell + effect, mount skipped, exactly as both hosts had it); `live/board/mod.rs` and
  `live/draft/mod.rs` each replace their ~17-line block with one call
  (`state.board.language_changed(state)` / `state.live.language_changed(state)`, both handles
  verified as `&self, &AppState` methods). Helper +29 lines in `live/mod.rs`, −~35 across hosts.
- `FE-app-live-terra:F3` — `live/draft/mod.rs`: `pub use` → `use` for
  `Bans, Spells, Comp, Enemies, Lane, LobbyScout, PickAdvisor, LanePlanColumn, PickCard,
  SquareView, Team`. `Img` stays `pub use teams::Img` because `topbar.rs:316` is its sole
  external user (grep-verified; no other `draft::<Name>` users exist in src/tests/tools).
- `DUP-cross-crate-sol-p1s3:F2` — `profile/mod.rs` local `lang_code` (−11 lines) deleted; all
  callers now use `Lang::code()` from companion-core (arms verified identical):
  `profile/accounts.rs`, `profile/history/detail.rs`, `profile/history/gold_curve.rs`,
  `profile/history/mod.rs`, `profile/history/row.rs`, `profile/pool.rs` (imports cleaned).
- `DUP-cross-crate-muse-p1s3:F4`, `FE-app-profile-muse:F5`, `DUP-cross-crate-sol-p1s3:F5` —
  `profile/history/mod.rs`: `ShapeNode` gained a `"path"` arm (line/path/polyline, default
  circle). `profile/lp_chart.rs`: `SparkShapeNode` deleted (−12 lines); spark shapes now render
  as `ShapeNode { shape: SvgShape { tag: shape.tag(), attrs: shape.attrs() } }` — same tags and
  attribute lists for every spark input (path/polyline/circle) and every history input
  (line/polyline/circle).
- `DC-app-profile-kimi-p1:F1` — `profile/collection_state.rs`: `CollectionState::cached`
  behind `#[cfg(test)]` (only callers: `collection_tests.rs`, grep-verified).
- `DC-app-profile-terra:F1`, `FE-app-profile-terra:F1`, `DC-app-profile-muse:F1`,
  `FE-app-profile-muse:F9`, `DUP-app-a-muse:F8` (cached part) — `profile/history/state.rs`:
  `cached_detail_ids`, `cached_timeline_ids`, `cached_timeline_v5_ids` behind `#[cfg(test)]`
  (only callers: `profile/history/chain_tests.rs`, grep-verified incl. `tests/` dirs).
- `DC-app-profile-kimi-p2:F2` — `profile/local_time.rs`: `PinnedYear`/`PinnedClock` behind
  `#[cfg(test)]`; `use_local_year` reads them only under `cfg(test)` (hook order per build
  unchanged; a production host never provides them — providers exist only in
  `identity.rs`/`lifecycle_tests.rs`/`ssr_tests.rs`/`local_time.rs` test modules).
- `DC-app-profile-kimi-p3:F5`, `DC-app-profile-muse:F2` (partial) — visibility narrowed:
  `profile/lightbox.rs` `CLOSE_MESSAGE` → private const, `close_lightbox` → private fn (both
  used only inside that file); `profile/search.rs` `ProviderDiagnostic` and `SearchRow`
  `pub` → `pub(crate)` (users: `history/detail.rs`, `accounts.rs`, `identity.rs` only).
- `FE-app-profile-muse:F7` — `profile/search.rs`: the two identical
  `document.querySelector('.profile-search-input')?.focus();` eval strings replaced by one
  `FOCUS_INPUT_SCRIPT` const.
- `FE-app-profile-muse:F8` — `profile/history/detail.rs`: the hand-built
  `details.data-provenance` disclosure (identical markup) replaced by
  `ProviderDiagnostic { error, lang }` from `profile/search.rs`.
- `FE-app-profile-muse:F3` — `profile/collection.rs`: the two `.col-seg` button blocks in
  `TopBar` extracted into one `SegmentRow` component (class/aria/buttons/`on_select:
  Callback<usize>`); `TopBar` keeps the category/grouping callbacks. Same classes, keys,
  `aria-pressed`, `data-i18n`. Roughly line-neutral; one markup copy instead of two.
- `Q-app-pages-muse:F6` — `profile/history/backfill.rs`: shared `finish_run` tail
  (note → optional `fill_history` reload → `end_run`) extracted from `run_sync`/`run_backfill`;
  command, args (region read stays after `begin_run`) and outcome fn remain per run.
- `DC-app-profile-kimi-p2:F3` — `profile/late_assets_tests.rs`: `publish_patch`/`fail_meta`
  now call the existing `handle_app(handle)` instead of repeating its 5-line body (−8 lines).
- `DC-app-profile-muse:F3`, `TEST-app-src-muse:F2` — `count`/`position`/`element_of` moved
  verbatim into `profile/test_support.rs` (`pub(super)`, +20 lines); identical local copies
  deleted from `profile/ssr_tests.rs`, `profile/history/ssr_tests.rs`,
  `profile/collection_ssr_tests.rs`, `profile/late_assets_tests.rs` (count),
  `profile/lifecycle_tests.rs` (position), with imports added (net −~36 lines). Bodies were
  compared line-by-line before moving; `render*`/`golden`/`img_tag` left alone (they differ).
- `TEST-app-src-muse:F5` — `profile/lifecycle_tests.rs`: removed the no-op
  `let _ = (Cell::new(0), ProfileState::default());` and the `Cell`/`ProfileState` imports it
  was keeping alive (both verified unused after removal). No test or assertion deleted.

## Deleted tests

none — no `#[test]` function was deleted or weakened. The only test-code removal is the no-op
statement above inside `a_language_change_starts_the_detail_chains_of_the_new_render`, which
asserted nothing (`let _ = (…)`); all assertions of that test are unchanged.

## Skipped

- `DC-app-live-kimi-p2:F1` (pet.rs test-only wrappers) — `crates/companion-app/src/pet.rs` is
  outside the owned paths; see "Needs another area".
- `DC-app-live-kimi-p2:F2` (tautological loading test) — the test in `live/loading.rs`
  exercises the live `LoadingGate`, not dead code, so rule 3 (DEAD WITH OWN TESTS) does not
  apply; it is also in the never-touch shell-window layer. Visibility is covered by
  `tests/preview/live.spec.js` as the lead noted.
- `DC-app-profile-kimi-p3:F1` (`profileView`) — removing the Rust writes
  (`profile/web_hooks.rs:42,98`) requires changing `tests/preview/profile-repair.spec.js:144`,
  a test outside the owned paths; [E3-TEST] allows no test change here. See "Needs another area".
- `DC-app-profile-kimi-p3:F2` (`render` ×10) — the `render<F>` helpers differ per file
  (different seed/panel wrappers around them); only `count`/`position`/`element_of` were
  byte-identical and were merged (above).
- `DC-app-profile-kimi-p3:F3` (poll helpers) + `DC-app-live-kimi-p1:F5` + `DC-app-live-muse:F5`
  (`in_runtime` ×5) — profile copies already live in `profile/test_support.rs`; the remaining
  `in_runtime` copies are in `live/draft/chain_tests.rs` (owned) and
  `builds/escape.rs:151`, `builds/patch_tests.rs:151`, `data/static_data.rs:1483`,
  `state.rs:772` (outside owned). `profile::test_support` items are `pub(super)`, so the draft
  tests cannot use them; the natural central home is outside the owned paths. See
  "Needs another area".
- `DC-app-live-muse:F7` (Inputs/Env builders) — lead-verified overlap is only part of the
  fields; the builders read different sources (board: handle db, `lang_of(prefs)`, detail-page
  browse state; draft: `lang_peek()`, `last_champ`, recent from profile, `#[cfg(test)]`
  `now_override`). A shared builder would change semantics; left as is.
- `DUP-app-b-terra:F3`, `DUP-cross-crate-sol-p1s2:F2`, `DC-app-live-kimi-p1:F4`,
  `FE-app-live-terra:F2`, `DUP-app-b-muse:F2` (rune tabs / skill head) — the duplicate
  counterparts live in `crates/companion-app/src/champs/detail/**`, outside the owned paths.
  See "Needs another area".
- `DUP-app-b-muse:F1`, `DC-app-live-kimi-p1:F3`, `ARCH-app-muse:F1` (eval bridges) — board and
  draft already share `draft::bridges::use_bridge` in the current tree (verified:
  `live/board/bridges.rs` imports it), so that part is already gone. Remaining copies are in
  `champs/escape.rs` and `builds/escape.rs` (own `NEXT_BRIDGE_ID`/frame), outside owned paths.
  See "Needs another area".
- `DUP-app-b-terra:F5` (drawer focus trap JS) — identical Tab-wrap JS in
  `live/board/bridges.rs:47` (owned) and `champs/escape.rs:44` (outside owned); extracting the
  shared fragment requires editing the champs script. See "Needs another area".
- `DUP-cross-crate-muse-p1s2:F9` (pick-advisor hidden blocks) — [CHECK] abgeschwächt; the
  eleven hidden blocks carry distinct ids/children/Remount epochs and the markup is pinned by
  SSR/Playwright. No extraction was provably byte-identical without compiling; left as is.
- `DC-app-profile-muse:F4` (HoldBackend vs Script) — lead-verified different semantics
  (hold/release vs park-once polling); merging would change test behaviour.
- `DUP-cross-crate-muse-p1s3:F7` (`spawn_forever` wrappers) — lead-verified: similar shape,
  different dependencies per chain; no shared helper without changing the chains.
- `DC-app-profile-terra:F2` (`HistoryBody::Matches.source`) — contradicted by the code: the
  field is read by test pattern assertions at `profile/history/chain_tests.rs:98` and `:733`
  (`Matches { source: HistorySource::Stored, .. }`). Deleting it would weaken those tests,
  which no [EXPLICIT] item names. (Production indeed only matches `..`, and the adjacent
  `HistoryNote::Stored` assertions already pin provenance — recorded here, not changed.)
- `DC-app-profile-muse:F2` (remaining lightbox items) — `OpenLightbox` is the element type of
  the `pub` field `ProfileHandle.lightbox` (`profile/mod.rs`), so narrowing it would break the
  public interface; `Lightbox` is used by the shell at `app.rs:247` (outside `profile/`),
  contrary to the lead's "no hits outside src/profile" for that item. Both left `pub`.
- `DUP-cross-crate-muse-p1s3:F2` (three wall clocks) — `profile::now_ms` is synchronous
  `SystemTime`; `builds::now_ms` is async and reads the page clock via
  `document::eval("return Date.now();")`. Different sources/semantics; unifying changes values.
- `FE-app-profile-muse:F4` (lazy-open pattern) — the three sites differ: `pool.rs` builds a
  panel once, `history/row.rs` builds once *and* spawns the detail fetch on first open,
  `history/detail.rs` tracks a `BTreeSet` of expanded strips. No behaviour-preserving common
  hook without changing toggle/fetch semantics.

## Needs another area

- `DC-app-live-kimi-p2:F1` — `crates/companion-app/src/pet.rs` (outside owned): put
  `pose_along` (line ~607), `settings_store` (~761), `presentation` (~772),
  `meals_after_two_offers` (~780) and `pub use pet::{anim_restored_keeps_reduce, grass_after,
  hour_override}` (~759) behind `#[cfg(test)]` (or move them into the test module at ~3469).
  Verified: production uses `pet::pose_along` qualified (lines 619, 1203); the wrappers'
  callers are only in the test module (3469–3592).
- `DC-app-profile-kimi-p3:F1` — `tests/preview/profile-repair.spec.js:144` (outside owned):
  stop assigning the bare `profileView` global there, then `window.profileView = …` writes in
  `crates/companion-app/src/profile/web_hooks.rs:42` and `:98` (owned, untouched here) can be
  removed. No Rust or JS reader of `window.profileView` exists (grep).
- `DUP-app-b-terra:F3` / `DUP-cross-crate-sol-p1s2:F2` / `DC-app-live-kimi-p1:F4` /
  `FE-app-live-terra:F2` / `DUP-app-b-muse:F2` — `crates/companion-app/src/champs/detail/`
  (outside owned): render the rune tabs and skill-head chips through the live board's
  components in `live/board/runes.rs` (or extract both to one shared component), keeping CSS
  classes and Playwright selectors byte-identical.
- `DUP-app-b-muse:F1` / `DC-app-live-kimi-p1:F3` / `ARCH-app-muse:F1` —
  `crates/companion-app/src/champs/escape.rs` and `crates/companion-app/src/builds/escape.rs`
  (outside owned): replace their private `NEXT_BRIDGE_ID` + frame installs with
  `crate::live::draft::bridges::{install_script, teardown_script, use_bridge}`, keeping the
  eval scripts byte-identical.
- `DUP-app-b-terra:F5` — `crates/companion-app/src/champs/escape.rs:44` (outside owned):
  extract the Tab-wrap JS fragment shared with `live/board/bridges.rs:47` into one const
  (e.g. in `live/draft/bridges.rs`) and splice it into both scripts unchanged.
- `DC-app-profile-kimi-p3:F3` / `DC-app-live-kimi-p1:F5` / `DC-app-live-muse:F5` —
  `crates/companion-app/src/dom_tests.rs` (outside owned) or a crate test-util module: add one
  shared `#[cfg(test)] pub fn in_runtime(...)` (and the noop-waker poll helpers) and point the
  five copies at it (`live/draft/chain_tests.rs:29`, `builds/escape.rs:151`,
  `builds/patch_tests.rs:151`, `data/static_data.rs:1483`, `state.rs:772`). The draft copy is
  owned but has no owned central home (`profile::test_support` is `pub(super)` to `profile`).

## Needs test-support feature

none — the `#[cfg(test)]`-gated items (`PinnedYear`, `PinnedClock`, `CollectionState::cached`,
`HistoryState::cached_*_ids`) are used only by `#[cfg(test)]` modules inside
`crates/companion-app/src` (grep over `src`, `tests/`, `tools/`, `scripts/`); no integration
test in a `tests/` directory and no other crate references them.

## Checks for the orchestrator

- App workspace (most likely to expose compile problems in this ticket):
  `cd crates/companion-app && cargo clippy --all-targets --all-features -- -D warnings && cargo test`
  — watch for unused imports after the visibility/`#[cfg(test)]` narrowing and the
  `SegmentRow`/`use_language_changed` helper signatures.
- Focused suites: profile SSR/lifecycle/collection/late-asset tests
  (`ssr_tests`, `lifecycle_tests`, `collection_ssr_tests`, `late_assets_tests`,
  `history::ssr_tests`, `history::chain_tests`) for the moved test helpers and the
  `#[cfg(test)]` clock/cache gating; `live::draft::chain_tests` and the bridges tests in
  `live/board/bridges.rs`/`live/draft/bridges.rs` for QAPP-001 and the language hook.
- `npm run verify` before commit (per CLAUDE.md) — in particular the preview specs covering
  the live tab language switch (`live.spec.js`), the collection TopBar category/grouping
  clicks, and the history detail diagnostics markup (`profile-repair.spec.js`), plus the
  QAPP-001 asset-version behaviour while catalogs are still loading.
