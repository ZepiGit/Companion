# C-app-13 report

Owned files changed: `crates/companion-app/src/theme.rs` (+5/-5), `titlebar.rs` (+42/-26),
`toast.rs` (+2/-2), `topbar.rs` (+35/-49), `write_queue.rs` (+56/-41).
`state_card.rs` unchanged (its findings are RULE/CROSS/DUP below).

## Done

- `theme.rs` — visibility (#17): `use_body_mode`, `use_theme`, `use_html_lang` and
  `ScaleOverride::resolved`/`flag` narrowed `pub` -> `pub(crate)`. Proof: repo-wide search —
  hooks used only in `app.rs` (same crate), `resolved` only in `theme.rs`, `flag` in
  `theme.rs` + `settings/appearance.rs` (same crate). `ScaleOverride` struct and `read` stay
  `pub` (integration test), `pending` was already private.
- `toast.rs` — visibility (#17): `Toast` and `show` narrowed to `pub(crate)`. Proof: `Toast`
  used in `app.rs:15,234`; `show` in `builds/mod.rs:427` and `live/board/mod.rs:317` — all
  in-crate. `ToastView` stays `pub` (integration test `tests/live_board_ssr.rs:18`).
  `TOAST_MS` was already a private `const` (#44, ALREADY).
- `write_queue.rs` — visibility (#104, also #78): aliases `LocalBoxFuture`, `SendWrite`,
  `SettleWrite`, `SpawnTask`, struct `WriteQueue` and methods
  `new`/`push`/`issued`/`take_failures_since`/`settled` narrowed to `pub(crate)`. Proof:
  repo-wide search for `companion_app::write_queue` finds zero external references; only
  `state.rs` in-crate uses them (`state.rs:31,73,131,141,149,156,201,301` and its test
  module at `state.rs:725`).
- `write_queue.rs` — docs (#79): module header, `settled()` doc and `DrainGuard` doc no
  longer cite `ui/storage.js` as a living specification; the FIFO/chain behaviour is now
  described self-contained. No code, order, timing or error text changed
  (`rg ui/storage|storage.js|writeQueue` over the file is empty afterwards).
- `write_queue.rs` — settlement dedup (#87): new `DrainGuard::finish_taken(settle, outcome)`
  now serves both `drain()` and `Drop for DrainGuard`. Identical behaviour proof: the write
  is taken out before the settlement runs (panic in settlement cannot double-settle), the
  settlement runs under the same `catch_unwind(AssertUnwindSafe(...))`, a failure is recorded
  via `record_failure`, then `note_settled` wakes waiters. `drain` passes the settle callback
  captured at dequeue (as before); `Drop` fetches the settle in use at the drop (as before,
  incl. the test-swapped settle) and passes `Err(ABANDONED)`; `draining` is still cleared
  last in `Drop`, so a push from a settlement only queues.
- `write_queue.rs` — key allocation (#96): `drain` no longer clones
  `ticket.key().to_owned()` before sending (previously allocated per write, success
  included); `finish_taken` reads `ticket.key()` only when recording an actual failure
  (`record_failure` still copies the key into its stored `String`).
- `write_queue.rs` — waker dedup (#97): `settled()` appends a waiter only when no existing
  waiter `will_wake` the polling task's waker. A re-polled task keeps the one entry that
  already wakes it; `note_settled` still takes and wakes all entries, so stale entries of
  dropped futures clear at the next settlement exactly as before.
- `titlebar.rs` — window buttons (#27): new private `WindowControl` component
  (`id`, `class`, `label`, `label_key`, `tray_on`, `children`) renders the shared button
  shell; minimize/maximize/close call it with the same values and the same `svg` children
  (maximize glyph still without `stroke_linecap`). Proof of identical output: same attribute
  order and values (`id`, `class`, `type="button"`, aria/title from the label, own
  `onmousedown` stop-propagation, `onclick` to `on_window_control(id, tray_on)`,
  `data-i18n-aria`/`data-i18n-title` from the key), so SSR substring assertions on
  ids/classes/keys are unaffected.
- `titlebar.rs` — tray flag (#33): `get(MINIMIZE_TRAY_V1) == Some("1")` replaced by
  `get_bool(MINIMIZE_TRAY_V1).unwrap_or(false)`. Identical for every input: `get_bool`
  (`prefs.rs:318`) maps `"1"`->true, `"0"`->false, anything else/missing->None->false.
- `topbar.rs` — champion assets (#55): deleted local `champion_assets()` (and the now
  test-only `CatalogState` import moved into the `#[cfg(test)]` module); the portrait now
  uses `state.data.static_data.read_assets().champ_icon_url(id)`. Equivalence proof: both
  read the same `Ready` meta's champion map (`Rc` shared instead of a fresh clone);
  `champ_icon_url` only reads `champs` + `portrait_version()` (`meta_version || version`),
  and a production `Ready` meta's version is non-empty because
  `StaticMeta::from_value` rejects an empty version (`assets_url.rs:98-104`), so the
  canonical `version = latest_patch()` (manifest-or-meta) never changes the result.
  Subscription is the same state-signal read (`read_assets` drops `state.read()`).
  `champion_assets` had no other caller.
- `topbar.rs` — icon closures (#67): `icon_failed`/`icon_loaded` merged into one
  `icon_mark(failed: bool)` factory closure; each call clones `icon_state` and produces the
  same `move |_|` handler setting `(failed, seen, epoch)` on the same `Cell`.
- `topbar.rs` — update badge (#68): `latest` is read once into a `&Value` and reused for
  `hidden` and `label` (the `url` read is unchanged). For a present non-string `latest`,
  `hidden` is still false and `label` still `""`; for missing `latest`, both extractions
  still yield `None`/empty — identical for every input.
- `topbar.rs` tests — tag slicing (#49): new `opening_tag(html, marker)` helper now serves
  `badge_hidden()` and the `portrait` closure in
  `a_refresh_retries_a_failed_portrait_and_leaves_a_loaded_one`. `chips()` keeps its
  inter-id slice (different range). Only test-only difference: a missing marker now panics
  via `expect` instead of slicing from offset 0 (the test failed either way).
- `topbar.rs` tests — fullscreen tails (#75): the identical closing sequence of
  `withdrawing_the_fullscreen_hint_closes_its_warning` and
  `the_fullscreen_warning_closes_while_the_hint_stands` extracted into
  `hint_again_shows_badge_without_warning(&mut Page, &AppState)` with the same
  apply/`run_effects`/assert steps. No test deleted, no assertion removed.

## Deleted tests

none — no test was deleted, skipped or weakened. Test-body changes are the two helper
extractions above (`opening_tag`, `hint_again_shows_badge_without_warning`) inside
`topbar.rs` only; all assertions are preserved verbatim.

## Cross

- #8 StateCard action props (state_card.rs, owned) — change to a single
  `action: Option<(String, Callback)>` prop (or a small struct) and update the callers
  outside owned paths: `champs/mayhem_hub.rs:160-161`, `champs/tier_lists.rs:317-318`,
  `profile/collection.rs:482-483`, `live/board/power.rs:58-59` (which passes `None`/`None`),
  plus `tests/ssr.rs` StateCard uses. Today every caller passes both halves or neither, so
  the silent half-set case in #8/#11 is latent API shape, not a live bug. Changing the prop
  types to `&'static str` (#9/#10) is the same edit set: all call sites pass literals or
  `&'static str` variables (`live/board/power.rs:55` `kind`, the conditional `body_key` in
  `mayhem_hub.rs:159`), so `.to_owned()` can go at those sites.
- #18 `ScaleOverride::read` (theme.rs) is used only by integration test
  `tests/settings_ssr.rs:49`. Gate it behind a `test-support` feature on companion-app
  (needs `Cargo.toml` of companion-app, outside owned paths and forbidden there) —
  "needs test-support feature".
- #19 `data-tauri-drag-region`: delete the four attributes in `titlebar.rs` (lines 45, 50,
  55, 62 in the pre-edit file) and the assertion `bar.contains(r#"data-tauri-drag-region"#)`
  in `crates/companion-app/tests/ssr.rs:297` in the same change. The native drag
  (`onmousedown` -> `dioxus::desktop::window().drag()`) is unaffected. Repo-wide search:
  no CSS, JS/eval string or Playwright spec reads the attribute; only that SSR assertion
  pins it (rule 8 forbids removing it from titlebar.rs alone).
- #20 `#patch-pill`: remove the always-hidden span in `titlebar.rs` (with its `main.js`
  comment), the assertion in `crates/companion-app/tests/ssr.rs:38-40`, and the `.patch-pill`
  rules in `crates/companion-app/assets/style.css:101`, `:216` and `:427`. Repo-wide search:
  no writer in Rust/JS/Playwright (no `refreshPatchPill` port exists); rule 8 forbids the
  removal from titlebar.rs alone while CSS/test mention it.
- #36/#38/#39 toast stores: `AppState.toast` (`state.rs:119,195`) and core
  `Dashboard.toast` (`companion-core/src/live_board/dashboard.rs:115`) are two stores kept
  in sync by `Effect::Toast` handling in `live/board/mod.rs:309-328` calling
  `crate::toast::show`, whose expiry calls back `board.toast_expired(generation)`. A
  single-store merge needs `state.rs` (drop the signal; `Toast` renders
  `board`'s dashboard toast), `live/board/mod.rs` (effect becomes timer-only) and
  `builds/mod.rs:425` `show_toast` (route non-live toasts through the dashboard), all
  outside owned paths. Note builds toasts currently bypass the board entirely.
- #40 `sleep_ms`: `toast.rs` already uses the canonical `crate::image::sleep_ms(u64)`.
  Delete `champs/mod.rs:496` `sleep_ms(u32)` and switch its callers
  (`champs/mod.rs:379,572`, `champs/picker.rs:175`) to `crate::image::sleep_ms(.. as u64)`;
  the eval result is discarded at every site, so `return 0` vs `return null` is
  unobservable. The trait method `sleep` (`settings/overlay/runtime.rs:246` decl,
  `settings/overlay/host.rs:67` impl) is a delegating adapter required by the overlay host
  trait, not a third copy. `champs/*` and `settings/*` are outside owned paths.
- #41 toast duration: add `pub const TOAST_MS: f64 = 5000.0;` to
  `companion-core/src/live_board/dashboard.rs`, use it in
  `companion-core/src/live_board/script.rs:231`, and derive the app constant in `toast.rs`
  as `TOAST_MS as u64` (keep the `u64` name local). The core edit is outside owned paths;
  types differ intentionally (core model-clock `f64` vs app DOM timer `u64`).
- #45 StateCard re-export: delete `pub use state_card::StateCard;` in
  `crates/companion-app/src/lib.rs:36` and change `crates/companion-app/tests/ssr.rs:11`
  to `use companion_app::state_card::StateCard;` (uses at ssr.rs:214,241). Repo-wide search:
  the re-export has no production reader. `TOAST_MS` part is ALREADY done (#44).
- #47 preview manifest line: `tests/preview/interaction-manifest.js:53` reason cites
  `topbar.rs:230`; update it to the current line of
  `div { id: "fullscreen-warning-modal", ... }` in `topbar.rs` (line 244 after this
  ticket's edits — locate by searching the symbol, line numbers shift with edits).
  `tests/preview/*` is outside owned paths. The topbar header `ui/` citations stay
  (rule 3 provenance).
- #48 retry epoch: extract the `(failed, last, epoch)` state machine into a `pub(crate)`
  helper in `crates/companion-app/src/image.rs` (e.g. a small struct with
  `epoch(sets)`, `mark_failed()`, `mark_loaded()` over `Rc<Cell<(bool, u64, u64)>>`) and
  use it from both `topbar.rs` (`icon_state`, `icon_epoch`, `icon_mark`) and
  `live/board/next_buy.rs` `TargetIcon` (`seen`, lines 115-145). Rendering stays separate:
  `TargetIcon` has the `sets == 0` plain-`img` branch and its own id/class/alt; only the
  epoch logic is shared. `image.rs` and `next_buy.rs` are outside owned paths.
- #54 catalog test seeding: add a seeding helper to `crates/companion-app/src/dom_tests.rs`
  (e.g. `seed_meta(state, &[(id, slug)])` writing `CatalogState::Ready(StaticMeta {..})`)
  and adopt at `topbar.rs` tests `page()` (103 Ahri/157 Yasuo),
  `live/draft/chain_tests.rs` `catalog(slug)` (~line 312) and
  `profile/lifecycle_tests.rs` (line ~70). Inputs differ per site, so the helper must take
  the champion rows/version as parameters.
- #61 Page slot seeding: the `Rc<RefCell<Option<AppState>>>` + `use_hook(AppState::new)` +
  `use_context_provider` + `slot.replace` + `slot.borrow().clone().expect(...)` pattern is
  repeated in `topbar.rs` tests `page()`, `pet.rs` `host()` (line ~3930) and
  `profile/lifecycle_tests.rs` `panel()` (line ~89). Add a `(Page, AppState)`-returning
  slot helper to `src/dom_tests.rs` (not owned) and adopt at those sites; the per-site
  seeding closures stay local.
- #62 `OpenRelease`: add `pub fn open_release(&self, url: &str)` to `AppState` in
  `state.rs` (spawn + `backend().invoke(CommandName::OpenRelease, json!({"url": url}))`)
  and call it from `topbar.rs` update badge (url from `state.update` notice) and
  `settings/app.rs:404` (url `CANONICAL_REPOSITORY_URL`). `state.rs`/`settings/app.rs` are
  outside owned paths.
- #86 panic payload text: add `pub fn panic_message(payload: &dyn Any) -> String` to
  `crates/companion-core/tests/common/mod.rs` (the inline extraction in `assert_case`,
  lines 97-102, becomes a call to it) and reuse it in
  `crates/companion-core/tests/profile_pool.rs:207-209`. The production
  `describe_panic` in `write_queue.rs` is a different context (prefix
  `"the host call panicked: "` + `"no message"` fallback) and stays. Core tests are
  outside owned paths; repo-wide search found these two core-test copies plus the
  production one (downcast order `String`-then-`&str` vs `&str`-then-`String` is
  unobservable, a payload is only one of the two types).

## Bugs

- #99 (`flush_errors_since` over-reports foreign failures) — trigger: surface A reads
  `seq = state.write_seq()`, pushes its write; surface B pushes a write after `seq` and B's
  write fails and settles before A's `flush_errors_since(seq)` reads the record.
  `take_failures_since(seq)` (`write_queue.rs:142`) removes and returns every failure at
  position `>= seq` present at read time, with no upper bound, so A's report contains B's
  key — A then treats its own (successful) write as rolled back. Fix needs an upper bound
  (end position captured when the flush starts): `state.rs` (outside owned paths) must pass
  it, so per rule 4 this is recorded, not implemented here.
- #100 (queued writes stranded after a dropped drain) — trigger: the drain future is
  dropped (executor cancels it) while more than one write is queued. The in-flight write
  is settled as abandoned by `DrainGuard::drop`, but the queued writes stay in
  `waiting` with `draining = false` and no successor is started (deliberate: spawning from
  a destructor can panic during VDom teardown, see the `DrainGuard` doc). Effect: until
  some later push starts a new drain, those writes are never sent and never settle, so a
  `settled()` flush awaiting them hangs. Recorded per rule 4; any fix is a behaviour/
  robustness change for central handling.

## Checks for the orchestrator

- `cargo fmt --all -- --check` in both workspaces (edited files were hand-formatted;
  `write_queue.rs` type-alias wrapping and `titlebar.rs` component parentheses are the
  likeliest fmt diffs — the app workspace has its own `Cargo.toml`/`rustfmt` run via
  `cd crates/companion-app && cargo fmt --all -- --check` per CLAUDE.md).
- App workspace: `cargo clippy --all-targets --all-features -- -D warnings` and
  `cargo test` in `crates/companion-app` — in particular the visibility narrowings
  (`theme.rs`, `toast.rs`, `write_queue.rs` items are now `pub(crate)`; only `state.rs`
  in-crate and the named integration tests use the kept-`pub` items), the
  `WindowControl` component in `titlebar.rs` (rsx children/shorthand attributes), the
  `icon_mark` factory and `read_assets()` switch in `topbar.rs`, and `finish_taken` /
  waker dedup in `write_queue.rs`.
- Targeted tests worth a first look: `tests/ssr.rs` (window chrome ids, state card,
  titlebar controls), `tests/settings_ssr.rs` (`ScaleOverride::read`),
  `tests/live_board_ssr.rs` (`ToastView`), `tests/live_draft_ssr.rs` (`Topbar`),
  topbar unit tests (fullscreen warning, banner portrait retry) and the 13
  `write_queue` unit tests (drain failure isolation, dropped drain, `settled()` wakes).
- Root workspace quick pass (`cargo test -p companion-core` is unaffected by signature
  changes — no core/API/persistence symbol changed; IPC names, payload shapes, pref keys
  and SQL migrations untouched).
- `npm run verify` before commit per CLAUDE.md: titlebar/topbar markup structure changed
  (component extraction, shared-assets read) though rendered output should be identical;
  the preview/Playwright suite pins ids/classes (`#window-minimize` etc., `.state-card*`
  untouched). No owned-file change affects preview fixtures or mocks.
- Manual grep sanity after the run: `rg "pub fn|pub struct|pub type" crates/companion-app/src/write_queue.rs`
  should show only `pub(crate)`; `rg "champion_assets" crates/companion-app/src/topbar.rs`
  should be empty.
