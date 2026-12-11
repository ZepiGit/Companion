# B-ovt-01 report

138 findings verified against the current code (repo-wide greps over all six crates'
`src`/`tests`, plus `docs` where test names were checked). Verdict counts:
DONE 32, ALREADY 16, FALSE 3, RULE 35, CROSS 11, NOCHANGE 10, DUP 31, BUG 0.
Files changed (17, all in owned paths): `callouts.rs`, `catalog.rs`,
`common/hangul_font.rs`, `common/wire_host.rs`, `drag.rs`, `evidence_clock.rs`,
`fonts.rs`, `gate.rs`, `hydration.rs`, `icons.rs`, `jungle_route_replay/mod.rs`,
`jungler_replay/mod.rs`, `minimap_replay/mod.rs`, `minimap_tool.rs`, `move_mode.rs`,
`move_mode_shell.rs`, `panel_augment_badges.rs` (281 insertions, 420 deletions by
`git diff --numstat`). No builds/tests/linters/writes via git were run (per ticket).

## Done

- Findings #21+#22 (hangul part) — `crates/companion-overlay/tests/common/hangul_font.rs`,
  `install_files`: `pub` narrowed to private. Proof: repo-wide grep for `install_files`
  shows only the definition and its single caller `install_fonts` in the same file.
- Finding #25 — `common/wire_host.rs`, `host`: the hand-built hello line replaced by
  `encode(&Message::Hello { protocol: PROTOCOL, role: Role::Host, pid: 1, hwnds: Vec::new() })`.
  Proof of identical bytes: `companion-ipc` codec serialises `Message` as
  `{"t":"hello","protocol":…,"role":"host","pid":1,"hwnds":[]}` + `\n` (`Role` is
  camelCase), exactly the previous `format!` string.
- Findings #22+#26 — `common/wire_host.rs`, `Reply` fields (`before`, `answer`,
  `behind`, `hang_up`): `pub` removed. Proof: grep for `.before`/`.behind`/`.hang_up`/
  `Reply {` outside `wire_host.rs` finds nothing; external users only call
  `ok`/`failed`/`after`/`then`/`and_hang_up`, and `host()` (same module) reads the fields.
- Finding #8 — `callouts.rs`: new `note_of(&OverlayState)` holds the single speech-note
  extraction; `note(&Run)` delegates to it, the local `speech` closure in
  `an_engine_error_shows_on_the_card_until_a_callout_succeeds` and the inline `Body`
  match in `without_a_speaker_nothing_is_said_and_the_card_says_why` are deleted and now
  assert on `note_of(&shell.state)`. Identical for the cards these tests build (present,
  `Body::Tracking`); a missing card now yields `None` instead of panicking in the
  engine-error test's first assertion (the no-speaker test still fails on `None != Some(..)`).
- Finding #14 — `catalog.rs`: deleted the local `preview_fixture()`/`preview_items()`
  one-line delegating wrappers; added `use common::{preview_fixture, preview_items};`
  (canonical implementations in `common/helpers.rs`, re-exported by `common/mod.rs`).
  All call sites unchanged.
- Finding #28 — `drag.rs`, `a_release_frame_saves_the_final_pointer_position`: rewritten
  on the existing `DragRig` (its PANEL rect is the same 50,50/160x60 box) using the
  `press`/`moved`/`release` helpers; the hand-built app/ctx/input scaffolding is gone.
  Assertions preserved: `rig.saves() == [(230.0, 130.0)]`, one save, key
  `overlayPanelPos_v1` (read via `rig.saved.saved`).
- Finding #30 — `drag.rs`: merged `RecordingShell` (finish only) and
  `RecordingPositionShell` (save only) into one `RecordingShell { finished, saved }`
  implementing both `Shell` methods; `DragRig.saved` and the finish-button test use it.
  Grep confirms no `RecordingPositionShell` references remain.
- Finding #35 — `evidence_clock.rs`, `Rig::state`: the inline storage seed deleted;
  the rig now seeds via the existing `storage_of(None)` in the same file. Entries are
  identical (same five keys/order; `storage_of(None)` uses the always-Tab timers hold,
  exactly the deleted inline value).
- Finding #42 — `fonts.rs`, `no_source_reads_the_font_folder_at_run_time`: the scan now
  recurses into subdirectories (`src/panels/…`) instead of only top-level `src/*.rs`.
  Proof of no false positives today: repo-wide grep for `assets/fonts` in
  `companion-overlay/src` finds only comments and `include_bytes!`/`include_str!` in
  `theme.rs`, none in `src/panels/`.
- Finding #47 — `gate.rs`, `default_on_switches_read_absent_as_on_and_opt_in_switches_read_absent_as_off`:
  default-on list extended with `Minimap`, `Live`; opt-in list with `Jungler`, `Relics`.
  Matches the product match in `src/gate.rs::switch_on` (opt-in =
  Wards/JungleRoute/Augments/Jungler/Relics; everything else defaults on).
- Finding #48 — `gate.rs`: new test `the_scoreboard_ignores_evidence_age_once_its_key_is_down`
  pins `ItemDiff`'s `Freshness::None` (absent from the `NO_AGE` list): with Tab down it
  stays visible on stale and on missing evidence, and `next_expiry` is `None`. (ItemDiff
  cannot simply join `NO_AGE`: `visible()` special-cases its hold key, so the existing
  `NO_AGE` assertions without a held key would fail for it.)
- Finding #60 — `hydration.rs`, `Calls`: deleted the `jungler` field (pushed by
  `fetch_jungler_snapshot`, never read — grep showed only the definition, the field and
  the push in this file) and emptied that trait method (`_id` ignored). `Calls` is not
  derived/compared/serialised, so the field participated in no behaviour.
- Finding #67 — `icons.rs`: renamed `a_detached_cache_never_asks_anyone` to
  `a_detached_cache_stays_pending_until_an_image_is_delivered` and added a second
  `Pending` look. `IconCache::detached()` sets `requests: None`, so "asks nobody" is
  structural and not observable through the public API; the new name states what is
  actually asserted. No other file references the old test name (grep).
- Findings #73/#97 — `jungle_route_replay/mod.rs` and `minimap_replay/mod.rs`,
  `cases()`: the golden file is parsed once into a `LazyLock` and each call clones the
  cached `Case`s (fields are `pub` in `common/helpers.rs`). Output identical;
  `helpers::golden_cases` still asserts the module name on first load.
- Finding #82 — visibility narrowing, all verified by repo-wide grep for external callers:
  `jungler_replay/mod.rs`: `FRAME_MS`, `origin_of`, `state_of`, `apply_event_op`,
  `panel_json`/`content_tree`/`draws_json` (free fns) `pub` → private (externally used
  `Run`/`Rig` methods such as `run.draws_json()`, `run.panel_json()`, `host.request`
  stay `pub`). `jungle_route_replay/mod.rs`: `state_of`, `origin_of`, `apply_op`
  `pub` → private (only used inside the module; `panel_jungle_route.rs` imports
  `case/cases/layer_json/panel_json/Rig/Run` only).
- Finding #98 — `minimap_replay/mod.rs`, `apply_op`: `pub` → private (only called by
  `Replay::apply` and `ShellRig::play` in the same module; grep finds no external caller).
- Finding #99 — `minimap_tool.rs`, comment in `the_tool_measures_are_the_pages`:
  removed the "Ticket 63" id (ticket rule 9); the `ui/overlay.html` provenance
  citation stays per rule 3.
- Finding #101 — `minimap_tool.rs`: deleted both local `field` closures (in
  `the_frame_moves_and_resizes_under_the_pointer` and
  `a_drag_that_starts_on_a_target_does_not_move_the_frame`), which were token-identical
  to the existing `field()` fn in the same file; calls now resolve to that fn.
- Finding #103 — `minimap_tool.rs`: early tests now use the file's own `xy()` /
  `is_dragging()` helpers (defined later in the file; Rust order does not matter):
  all `(field(&rig, "X"), field(&rig, "Y"))` tuples replaced by `xy(&rig)` and all
  inline `rig.shared.lock()…minimap_tool().dragging()` checks by `is_dragging(&rig)`.
  `is_dragging`'s body was rephrased (bind the lock first) so the replacement could not
  recurse into itself; `xy` is definitionally `(field X, field Y)`.
- Finding #102 — `minimap_tool.rs`: extracted `assert_old_press_ended(rig, press)`
  holding the token-identical tail shared by `the_end_of_move_mode_ends_a_frame_drag`
  and `a_frame_that_goes_away_ends_its_drag` (move-away, unchanged `xy`, not dragging,
  release, `assert_fresh_press_drags`); both tests keep their distinct setups.
- Finding #108 — `move_mode.rs`, `the_page_shows_every_movable_panel_in_move_mode`:
  comment corrected ("all seven panels" → the six `Panel::MOVABLE` panels) and
  `itemdiff` golden facts now asserted (display `block`, outline `2px dashed`).
  Proof: all 12 scenes in `tests/golden/overlay_theme.json` `moveMode.*.during.itemdiff`
  carry those values (checked with a script); ItemDiff is in the golden but not in
  `Panel::MOVABLE` (6 entries in `src/gate.rs`).
- Finding #112 (owned part) — `move_mode_shell.rs`: deleted the local `item_db()`
  wrapper (one caller in `Rig::new` now calls `preview_item_db(None)` directly, the
  identical body) and its now-unused `ItemDb` import.
- Finding #114 — `move_mode_shell.rs`: extracted `hidden_window_round(rig, scenario)`
  for the sequence shared by `a_window_hidden_through_the_update_keeps_the_content_the_page_kept`
  and `a_populated_timeline_stays_through_a_hidden_window_in_move_mode`
  (hide window → game over via `live_of(scenario, inGame=false)` → move mode on →
  show window); both tests keep their own before/after assertions.
- Finding #116 — `move_mode_shell.rs`: extracted `scenario_text(scenario)` (path +
  read + expect) shared by `play()` and `live_of()`.
- Finding #117 — `move_mode_shell.rs`: extracted `PLACEHOLDER_KEYS` const for the
  identical six-key list in both placeholder-name tests.
- Finding #118 — `move_mode_shell.rs`, `assert_opacity_follows`: signature changed from
  `plates: &[&str]` (+ local `use Panel` and a string→Panel mapping closure that
  panicked on anything but items/skills) to `plates: &[Panel]`; `Panel` is now imported
  at file top and both callers pass `&[Panel::Items, Panel::Skills]`.
- Finding #120 — `panel_augment_badges.rs`: hoisted one file-level `flatten()` and
  deleted both nested copies (`painted_in`, `flattened_frame` bodies were identical);
  `text_of` now delegates to the existing `text_was_painted` (same tuple, same panic
  message); deleted the `revision_of` alias and its single caller `short_lived_ratings`
  now calls `revision(number)` directly. Grep: no `revision_of`, one `fn flatten`.
- Finding #126 — `panel_augment_badges.rs`: the inline `inner_rect = None` /
  `inner_rect = Some(...)` blocks in `a_window_that_has_not_reported_its_position_draws_no_plate`
  and `a_window_away_from_the_desktop_origin_shifts_the_plates_with_it` replaced by the
  existing `Rig::lose_window_position()` / `Rig::move_window_to(pos2(100, 50))`
  (identical bodies, same 1920x1080 size in `move_window_to`).
- Finding #129 — `panel_augment_badges.rs`: hoisted the identical `close` closures in
  `small_client_layout` and `mayhem_plates_then_shifted` to `close_enough(a, b, what)`;
  all five call sites updated (grep: no bare `close(` remains).
- Finding #130 — `panel_augment_badges.rs`: removed the always-`1.0` `scale` parameter
  from `painted_shapes`/`painted_clipped`/`painted_in`; `painted_in` now fixes
  `PanelCtx.scale = 1.0`. Proof: every call site in the file passed `1.0` (grep before
  the change); after the change grep for `, 1.0)` argument patterns and for the old
  signatures finds nothing.
- Finding #132 — `panel_augment_badges.rs`: deleted the legacy-CSS block at the end of
  `the_colours_are_what_the_overlay_document_computes_for_the_plates` (it asserted only
  that frozen `legacy-overlay.css` fixture text contains declarations; it calls no
  product code). The product assertions above it (`Colors::from_theme`, `tone`,
  `overlay_element`/`overlay_token`) are untouched; `repo_root` remains used by
  `scenario_snapshot`. This also removes the "Ticket 63" mention in that block.

## Deleted tests

None. No whole test was deleted. (One assertion block inside a test was deleted instead:
the legacy-CSS block in finding #132 above, which asserted only on its own fixture
text. The revised drag release test in #28 and the renamed icons test in #67 keep all
of their original assertions.)

## Cross

- #1/#2/#3/#24 (bridge handshake duplication): `bridge_frame.rs` is never-touch
  (ticket rule 5), so nothing was edited there. Exact central change: add a
  `handshake` helper to `crates/companion-overlay/tests/common/wire_host.rs` that owns
  the duplex split + hello exchange both copies share, have `wire_host::host` call it,
  include `wire_host` in `bridge_frame.rs` (`#[path = "common/wire_host.rs"] mod wire_host;`
  like `hydration.rs` does), replace the inline handshake in
  `on_a_thread_pool_the_requests_leave_in_the_order_of_the_frames` with the helper, and
  delete the inline copy. Note the wire-host `host()` itself cannot be reused there:
  the thread-pool test must receive *no* replies, which `host()` would send.
- #4 (`NoEvents` always-empty queue in `bridge_frame.rs`, never-touch): replace
  `NoEvents(VecDeque::new())` in `slow_host` with `futures_core::stream::empty()`,
  delete the `NoEvents` struct + `Stream` impl, and delete the `VecDeque`/`Pin`/
  `Context`/`Poll` imports if they become unused in that file (they are used only by
  that impl today).
- #5/#7 (tautological `MARKER_CAP` test in `bridge_frame.rs`, never-touch): delete
  `at_most_thirty_two_markers_reach_the_bridge` and drop `MARKER_CAP` from the
  `minimap_layer` import in `bridge_frame.rs`. Coverage is not lost:
  `companion-core` test `the_frame_holds_at_most_thirty_two_markers`
  (`crates/companion-core/src/overlay/minimap_layer.rs`) pins the cap behaviourally.
- #11 (catalog/panel_skills `TestClock` + `until`): both bodies are token-identical in
  `catalog.rs` and `panel_skills.rs` (the latter not owned). Add `TestClock` (implements
  `companion_overlay::catalog::Clock`) and `until` to
  `crates/companion-overlay/tests/common/helpers.rs`, delete both local copies, and
  import them from `common` in `catalog.rs` and `panel_skills.rs`.
- #17 (fixture re-read per call): add a `LazyLock` cache for the parsed fixture value
  (and/or normalised items) inside `preview_fixture()`/`preview_items()` in
  `crates/companion-overlay/tests/common/helpers.rs` (not owned). Callers clone the
  returned `Value`, so caching is behaviour-identical.
- #46 (`theme::install_fonts` test-only): in `crates/companion-overlay/src/theme.rs`
  (not owned) delete `install_fonts` and `install_fonts_with`; in
  `tests/common/helpers.rs` make `install_test_fonts_plain` call
  `install_fonts_and_faces(ctx, FontFiles { regular: Some(..), bold: Some(..), system_mono: None }, SystemFaces::default())`
  (exactly what `install_fonts_with` did); in `tests/fonts.rs` make the junk-input
  scope test call `install_fonts_and_faces` with junk bytes the same way.
- #50 (dead `timers_visible`): delete `PanelGate::timers_visible` in
  `crates/companion-overlay/src/gate.rs` (grep: no production caller; only
  `tests/gate.rs`) and delete `the_timers_panel_opens_when_either_row_group_is_allowed`
  in `tests/gate.rs` with it.
- #58/#59 (snapshot harness with game background): extract a helper in
  `common/helpers.rs` (not owned) that builds the harness (size, dark `GAME`
  background rect, fonts) around a caller-supplied paint closure; use it from
  `heatmap.rs::layer_snapshot`, `panel_jungler.rs::card_snapshot` and
  `panel_jungle_route.rs::plate_snapshot`/`path_snapshot` (the latter two not owned).
  The paint steps differ per panel, so the helper must take the paint step as a parameter.
- #65/#66 (PNG builders): move the generic PNG encoder (`encode_with`/`base64_of` in
  `icons.rs`, not owned-file `panel_wards.rs`/`panel_next_buy.rs` have narrower local
  copies) into `common/helpers.rs` (not owned) and call it from `icons.rs::rgba_png`,
  `panel_wards.rs::png_of` and `panel_next_buy.rs::common_png`.
- #92 (replay `origin_of`): the `jungle_route_replay` and `jungler_replay` copies are
  identical; add `origin_of` to `common/helpers.rs` (not owned, needs
  `companion_core::overlay::minimap_layer::Origin`), delete both copies and call
  `helpers::origin_of` (both modules already `use crate::common::helpers`). Minimap's
  inline origin in `Replay::new` differs on null coordinates (`unwrap_or(0.0)` vs the
  pair's `NaN` for unwritable oracle coordinates) — only fold it in if the null
  fallback is deliberately unified.
- #98 (remainder): the `derive(Clone)` on `HandClock` lives in `common/helpers.rs`
  (not owned). If the orchestrator confirms no `HandClock` clone exists anywhere
  (my grep for `clock.clone()` in the replay/minimap files found none), drop the
  derive there. The owned part (`minimap_replay::apply_op` narrowing) is done.
- #112 (remainder, `champion_table`): canonical home would be `common/helpers.rs`
  (not owned) as e.g. `champion_table(meta: &Value) -> ChampionTable`; the three
  current copies take different metas (move_mode_shell and panel_skills build the same
  Ahri/Kaisa/Jinx table by different routes; panel_wards uses its five-champion
  roster), so the helper must accept the meta value. Update `move_mode_shell.rs`,
  `panel_skills.rs`, `panel_wards.rs` to call it and delete the locals.

## Bugs

None verified. No finding was given the BUG verdict: the candidates that describe
faulty-looking behaviour turned out to be test-quality/coverage issues (#16 discarded
results, #44 guard gaps, #47/#48 missing panel pins). For #47/#48 the missing pins were
added in the owned test file (see Done); #16 and #44 are recorded as NOCHANGE/RULE in
the TSV with reasons, not as product bugs — no product code was shown to misbehave.

## Checks for the orchestrator

- Run the gates (none were run here): `cargo fmt` (formatting was not run; a few new
  lines, e.g. the longer `assert_opacity_follows` call sites and the catalog import
  order in `catalog.rs`, may need rustfmt), clippy `-D warnings`, and the overlay test
  binary (`cargo test -p companion-overlay --tests`, single-threaded per project
  history for overlay binaries).
- Highest-risk edits to watch in that run: (1) `wire_host.rs` hello via
  `encode(&Message::Hello{..})` — must be byte-identical for the session handshake;
  (2) `drag.rs` release test on `DragRig` — `DragRig` times start at 1.0 and increment
  per frame versus the original explicit 0/1/2, but every other gesture test already
  runs on `DragRig`, so the pattern is proven in the same file; (3) `gate.rs` new
  ItemDiff test — relies on `visible()` returning true for ItemDiff when Tab is down
  regardless of evidence (special-case in `src/gate.rs` before the freshness check);
  (4) `fonts.rs` recursive guard — relies on no `assets/fonts` string outside
  `include!`/comments anywhere under `src/` including `src/panels/` (grep-verified
  before the change); (5) badges `painted_in` scale fix at 1.0 and `close_enough`
  hoist (pure renames); (6) replay `cases()` `LazyLock` caches — `Case` fields are
  `pub`, and each call still clones, so callers that mutate their copy are unaffected.
- After the run, re-grep the deleted symbols to confirm zero references remain:
  `RecordingPositionShell`, `revision_of`, `install_files` (external), `Reply` field
  reads outside `wire_host.rs`, `painted_shapes(…, 1.0)`, bare `close(` in
  `panel_augment_badges.rs`, `let field = |` in `minimap_tool.rs`, `fn item_db` in
  `move_mode_shell.rs`.
- The CROSS items above need owners for `bridge_frame.rs` (never-touch), `src/theme.rs`,
  `src/gate.rs`, `common/helpers.rs`, `panel_skills.rs`, `panel_wards.rs`,
  `panel_next_buy.rs`, `panel_jungler.rs` and `panel_jungle_route.rs`.
