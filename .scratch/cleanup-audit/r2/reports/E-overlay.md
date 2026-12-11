# E-overlay report

122 rows (115 CROSS + 7 BUG): DONE 36 (31 CROSS + 5 BUG), ALREADY 1, SKIP 85.
(Two font bug fixes, B-ov-03#151/B-ov-04#39, were implemented, verified, then
reverted on follow-up because they change painted fonts against the frozen
snapshots; both rows are SKIP in the TSV.)
Owned paths only (`crates/companion-overlay/**`); no companion-core/companion-ipc edits.
The overlay `test-support` feature already existed (dev-dependency self-reference),
so all test-only gating below uses it; the feature-less lib build stays warning-free.

## Done

### Bug fixes (see `## Bug fixes` for details)

Five of the seven BUG rows, each written test-first (failing before the fix).
The two font rows (B-ov-03#151, B-ov-04#39) were also implemented test-first
and verified, then reverted on follow-up — see their entries below and
`## Skipped`.

### Test-only production API gated behind `test-support`

- `app.rs`: `OverlayApp::{painted, panel_boxes, timeline, with_reduced_motion}`.
- `backend_pipe.rs`: `PipeBackend::startup_into`.
- `catalog.rs`: `LoadTicket::waits_for_the_manifest`, `Claim::install`,
  `ItemCatalog::{status, finish_load, manifest_told, note_asset_versions}`,
  `CatalogSync::follow`, `load_item_db` + `Loaded` (with its `status_args`/
  `CatalogStatus` imports gated).
- `icons.rs`: `decode_png` split into private `decode_png_bytes` (production
  path via `decode_reply`) + gated pub wrapper.
- `jungler.rs`: `PulseClock::started_ms`.
- `move_mode.rs`: `Retained::apply`.
- `panels/item_diff_scoreboard.rs`: `placement`/`number` gated wrappers over
  private `placement_of`/`number_of` (internal paint keeps using the inners;
  `Placement` stays pub as their return type).
- `panels/jungler.rs`: `plate_size`/`paint`/`boxes` wrappers gated (production
  uses `plate_size_with`/`paint_with`).
- `preview.rs`: `PreviewScenario::{storage, overlay_control}`,
  `PreviewRuntime::{scenario_names, answer_jungle_route}` gated (with the
  `GetJungleRouteArgs`/`JungleRouteSide` import). `visible`/`loadscreen_tracks`
  intentionally stay pub — see Skipped.

### Dead code deleted

- `lib.rs`: `demo_panel` spike deleted with `tests/smoke.rs` (only caller).
- `gate.rs`: `PanelGate::timers_visible` deleted (no production caller).
- `panels/mod.rs`: `PanelCtx.scale` deleted (written everywhere, read nowhere);
  `panel_ctx()` signature narrowed accordingly.
- `panels/loadscreen.rs`: `loadscreen::env` pass-through deleted; tests call
  `OverlayState::loadscreen_env` directly.
- `panels/next_buy.rs`: `next_buy::paint` wrapper deleted; its single test
  caller uses `paint_with(..., MIN_CONTENT_WIDTH)`.
- `panels/item_diff_scoreboard.rs`: dead `full`/`subtle` background rendering
  and the `overlayBackground_v1` read in `app.rs` removed (`overlayBackground_v1`
  has no writer anywhere in the repo; every caller passed `"none"`).
- `jungle_route.rs`: `ring_animates` deleted (production already used
  `OverlayState::animates()`; tests repointed, explicit reduced-motion now via
  `set_system_reduced_motion`).
- `store.rs`: write-only receipt fields `overlay_control`, `global_key`,
  `loading_screen`, `app_storage_changed` deleted with their writes, getters
  and the now-dead `Parsed<OverlayControlPayload>` impl. Store tests now
  assert the events' effects (master switch accepted, prefs fed) instead of
  the deleted receipts; no assertion's meaning changed.
- `cli.rs`: `apply_pending_window` deleted (inlined into selftest, see below).

### Merges and small behavior-preserving changes

- Shared plate constants in `panels/mod.rs` (`PLATE_PADDING`, `PLATE_MIN_WIDTH`,
  `PLATE_MAX_WIDTH`); `jungle_route`/`jungler` alias them, `next_buy`/`skills`
  re-export `PLATE_PADDING` so test pins (`next_buy::PLATE_PADDING`,
  `skills::PLATE_PADDING`, `jungler_panel::MIN_WIDTH` in app) are unchanged.
- `OverlayState::language_lang()` added in `store.rs`; the
  `lang_of(&state.language())` roundtrips in app/jungle_route/minimap/
  augment_badges migrated to it. `lang_of` stays for the `&str` callers.
- `Shell` trait gained empty defaults for `save_panel_pos`/`finish_move_mode`;
  `Asks` overrides deleted (also the product `NoShell` impl and empty test
  overrides in replay/integration/hydration shells). A shared
  `common::NoShell` now lives in `tests/common/mod.rs`; the two local test
  copies were deleted.
- `drag.rs`: `PanelDrag::start` returns `()` (its bool was always true);
  app call site and drag tests updated.
- `store.rs`: local `WAKE_MARGIN` replaced by `crate::app::EXPIRY_MARGIN`
  (same 1 ms; this was B-ov-01 report #43, not a separate overlay.md row).
- `preview.rs`: `fixtures_dir(flag)` owns the default scenarios path; both
  cli.rs constructions collapsed to it.
- `item_diff_scoreboard.rs`: `GOLD` const deleted; `paint` takes the gold
  colour (app passes `theme.gold`, test passes `Theme::overlay().gold` —
  identical `#c8aa6e`).
- `selftest.rs`: pending-window apply inlined as
  `SelftestApp::apply_pending_loadscreen` (the cli.rs helper it called was
  deleted). Win32 readers centralized: `window::ex_style`/`window::window_rect`
  added in `window.rs` native (`apply` uses them too); selftest's local
  `window_rect`/`ex_style` readers and the raw `GetWindowRect` in
  `capture_pixel_checks` deleted. The selftest JSON evidence keeps its tuple
  shape at the reporting boundary.
- Snapshots: the two font bug fixes (B-ov-03#151, B-ov-04#39) were first
  implemented and changed rendered pixels in 40 snapshot PNGs (`move_mode_filled`,
  six `next_buy_*`, 14 `scenario_*` pairs, five `wards_*`). On follow-up they
  were reverted exactly (HEAD font behaviour restored in next_buy.rs/wards.rs,
  their two tests removed) and every regenerated PNG was restored with
  `git checkout HEAD -- <png paths>`. No snapshot file differs from HEAD
  afterwards (`git status --short crates/companion-overlay | grep png` is
  empty), and the full suite passes against the committed snapshots without
  `UPDATE_SNAPSHOTS`.

## Bug fixes

- **B-ov-01#68 — jungler card ignores the opacity slider in move mode.**
  Defect: `Frozen::models()` hardcoded `DEFAULT_OPACITY_PERCENT` (55) and
  `set_opacity` never reached the jungler card (its opacity comes from
  `Models.opacity_percent`). Fix: `Frozen` carries `opacity_percent`,
  initialized from the current slider value at freeze time, updated by
  `set_opacity`, used by `models()`. Test:
  `frozen_models_carry_the_slider_opacity_to_the_jungler_card` (app.rs unit test;
  failed at 55 before, passes at 80 after).
- **B-ov-01#71 — poisoned shared-store lock silently skipped forever.**
  Defect: five frame-path sites in `app.rs` used `if let Ok`/`let Ok else
  return`, so after a panic poisoned the lock the frame stopped adopting
  state and dropped saves. Fix: all five sites recover via
  `unwrap_or_else(|poisoned| poisoned.into_inner())`, matching
  catalog/cli/icons. Test:
  `a_poisoned_shared_store_still_adopts_frame_reports` (poisons the mutex via a
  panicking thread, then reports a loadscreen view through `OverlayApp`).
- **B-ov-02#20 — preview window size ignores `--fixtures`.**
  Defect: `preview_window_size` always resolved the source-tree fixtures dir.
  Fix: it takes the resolved `&FixturesDir`; `run()` passes
  `preview::fixtures_dir(args.fixtures.as_deref())`. Test:
  `preview_window_size_reads_the_given_fixtures_directory` (temp fixtures dir
  with a 2560×1440 recorded rect; fallback before, 2560×1440 after).
- **B-ov-03#151 — next_buy gold text in the wrong font family. REVERTED.**
  Verified defect (`.orow .gold` is `var(--font-mono)`, measurement and paint
  used generic Monospace) and a fix was implemented and test-verified
  (`gold_font` = `css_mono(ctx)`), then reverted on follow-up: it changes
  painted fonts against the frozen snapshots, so it needs an owner decision
  and a snapshot refresh. HEAD behaviour restored; the added test removed.
- **B-ov-04#39 — wards panel in the wrong font family. REVERTED.**
  Verified defect (`.ward-counter` follows `--font-mono`; wards used generic
  Monospace and `mono_bold`) and a fix was implemented and test-verified
  (`mono`/`title_font` on the css_mono stack), then reverted on follow-up for
  the same reason as B-ov-03#151. HEAD behaviour restored; the added test
  removed.
- **B-ov-04#148 — total voice-listing failure swallowed silently.**
  Defect: `Engine::new` turned a `voice_tokens()` Err into an empty read via
  `unwrap_or` with no log. Fix: pure `tokens::or_empty` maps Err to an empty
  read plus a `speech voices could not be listed: …` note (partial cuts keep
  `speech voices listed in part: …`); the engine `eprintln!`s the note. Tests:
  `a_total_voice_listing_failure_is_reported_not_swallowed`,
  `a_partial_voice_listing_keeps_its_tokens_and_reports_the_cut`.
- **B-ov-05#147 — write chain silently drops tickets when its drain task ends.**
  Defect: `WriteChain::push` discarded the send result (`let _ = …`). Fix:
  `push` returns `Result<(), Box<QueuedWrite>>`; the pipe shell settles a
  returned ticket through `write_failed` (rollback) and logs the drop. Test:
  `a_push_to_a_dropped_chain_returns_the_write_for_settlement`
  (tests/writes.rs; existing writes tests updated to the new signature).

## Deleted tests

- `the_timers_panel_opens_when_either_row_group_is_allowed`
  (tests/gate.rs) — deleted with `PanelGate::timers_visible`. Proof: repo-wide
  grep showed no production caller; the test was the wrapper's only caller and
  pinned only the wrapper's OR of two `visible()` calls that remain covered
  through `PanelGate::visible`/`timeline_key` tests.
- `demo_panel_renders_the_gold_label` (tests/smoke.rs, whole file) — deleted
  with `demo_panel`. Proof: `demo_panel` (lib.rs spike) had exactly one caller,
  this test; no product path paints through it.

No other test was deleted. Assertions removed elsewhere only where the deleted
receipt fields were pinned (tests/store.rs fresh-store and receipt-time
asserts, replaced by effect asserts) or where `PanelDrag::start`'s always-true
bool was asserted (the following `active()`/`pos()` asserts remain).

## Skipped

Grouped by reason; per-row notes are in the TSV.

- **Home is another crate / settled (companion-core, companion-ipc,
  companion-app):** A-core-01#135, A-core-03#146, A-core-06#38/#50/#110/#111,
  A-core-07#165, A-core-08#120, A-core-10#73, A-ipc-01#5 (ipc half),
  B-ov-01#48/#126/#143/#151/#152, B-ov-02#52/#53/#55/#60, B-ov-03#90,
  B-ov-04#56/#62, B-ov-05#36, B-ovt-02#2, C-appt-02#14.
- **Never-touch files (rule 5) / handled centrally:** B-ov-01#9 (GateInput
  shape touches bridge_frame.rs), B-ov-01#115/#116 (bridge_frame.rs/ipc),
  B-ov-02#47 (bridge_frame.rs caller), B-ov-05#137 (win_overlay.rs remainder).
- **Frozen snapshots:** B-ov-01#1, B-ov-03#118, B-ovt-02#103 (deleting
  `panels::paint`/`PanelModel` needs the snapshot test and file removed
  centrally). The font-bug snapshots briefly regenerated for
  B-ov-03#151/B-ov-04#39 were restored to HEAD (see Done).
- **Painted-font decisions (verified, reverted on follow-up):** B-ov-03#151,
  B-ov-04#39 — verified; changes painted fonts, needs an owner decision and a
  snapshot refresh.
- **Partial — done as far as the feature-less build allows:** B-ov-02#88
  (started_ms gated; `RingClock::observe` bool kept, replay tests pin the
  restart signal), B-ov-02#172 (placement/number gated; `Placement` stays pub
  as the internal return type), B-ov-04#47 (storage/overlay_control gated;
  visible/loadscreen_tracks stay pub or their fields go dead-code in the
  feature-less lib), B-ov-04#43 (wards consts read by wards.rs production code;
  gating needs cfg-duplicate definitions), B-ov-04#129 (speech submodules are
  used by the Windows engine in the same file).
- **Design/risk — needs a signature or parameterization design first:**
  plan-once rows B-ov-03#1/#61/#148, B-ov-04#18; labelled-text conversions
  B-ov-03#13, B-ov-04#3; B-ov-03#72 (loadscreen reduced-motion seam);
  B-ovt-02#51/#61/#62 (ShellRig/harness parameterization); B-ov-03#141 (mono
  helper merge not done); B-ov-01#8/#111 (store
  caching/wire-parse signature changes); B-ov-02#13 (LockExt home is central).
- **Not reached (time-boxed; work stopped early enough to leave everything
  compiling, formatted and tested):** A-core-08#11/#62 overlay-side repoints,
  B-ov-01#10 (core half), B-ov-02#172 remainder, B-ov-03#72, B-ov-04#3,
  B-ov-05#79/#81/#100/#104/#107 (LeagueSans seam), B-ov-05#136/#139,
  B-sens-02#48/#83, and the tests/common consolidation rows B-ovt-01#1/#4/#5/
  #11/#17/#58/#65/#92/#112, B-ovt-02#9/#39/#40/#41/#44/#58/#60/#63/#84/#85.

## Final checks

All with `CARGO_TERM_COLOR=never`, `-j 6`, in `crates/companion-overlay`:

- `cargo fmt -p companion-overlay` — exit 0.
- `cargo clippy -j 6 -p companion-overlay --lib -- -D warnings` — exit 0.
- `cargo clippy -j 6 -p companion-overlay --all-targets --all-features -- -D warnings`
  — exit 0.
- `cargo test -j 6 -p companion-overlay -- --test-threads=1` — exit 0,
  **928 passed, 0 failed** (26 lib unit tests included; run without
  `UPDATE_SNAPSHOTS` against the committed snapshots, none of which differs
  from HEAD).

Open risks for the parent: (1) B-ov-03#151/B-ov-04#39 remain verified font
defects awaiting an owner decision plus a snapshot refresh (40 PNGs changed
when the fixes were applied, then restored); (2) companion-app was not compiled in this ticket (only the four
allowed commands were run) — the gated items were verified unused by
companion-app via grep, and `pub` items it reads (e.g. window title/helpers)
were kept, but the parent's full gates should confirm; (3) the speech engine
change is Windows-only code verified by unit tests of the pure helper plus
compilation, not by a live SAPI run.
