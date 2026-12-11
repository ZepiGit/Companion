# E-app report

247 rows total: 57 DONE, 2 ALREADY, 188 SKIP. Per-row verdicts with notes are in
`.scratch/cleanup-audit/r2/verdicts/E-app.tsv`.

## Done

### Bug fixes (behavior changes, each with a failing-first test — details below)

- C-app-01#146 Enter in item search skips quick-pick hits; C-app-07#138 mastery
  promotion; C-app-09#152 read_detail fallthrough; C-app-11#38 tab button ids;
  C-app-11#69 pet card in the settings search index; C-app-11#72 settings_json
  escaping; C-app-12#148 snapshot_entries verdict; C-appt-01#24/#65 raw-catalog
  i18n tests; C-appt-01#87 exact CSP img-src test; C-appt-01#99 golden zip
  length check; C-appt-02#84 single-pass text_of decode; C-css-01#9
  .preview-muted rule; C-css-01#32 undefined CSS variables; C-css-01#33
  .state-chip--success rule.

### Test-only production API behind the new `test-support` feature

Cargo.toml gained `[features] test-support = []` plus the self dev-dependency
(the only manifest change). Gated with `#[cfg(any(test, feature = "test-support"))]`:
`apply_meta` (C-app-04#166), `CardCtx::quiet` (C-app-11#84),
`ScaleOverride::read` (C-app-13#18); `TIMER_ENTRY` (C-app-11#137), board
`live()` (needed by C-app-07#21) and the `StateCard` re-export (C-app-13#45)
keep a `pub(crate)` form in the shipped build via dual cfg / delegating inner
fn. `builds::in_runtime` is pub under the feature so integration tests share it
(C-app-01#33, C-app-04#129, C-appt-02#3). The feature-less lib/bins build is
warning-free (clippy below).

### Dead code removed

- `draft_name` write-only signal (field, init, sync) — C-app-04#63.
- `Facts.ticks` field and increment — C-app-11#141, C-app-12#46.
- Test-only `skill_order` reader + `SkillContext` in data/builds.rs — A-core-08#110.
- `data_root` pass-through; callers use `companion_backend::paths::data_dir` — C-app-05#95.
- `second_start` helper; `claim()` inlines the mutex check — C-app-05#104.
- `desktop/smoke.rs` inlined into main.rs `SmokeShell`; file deleted — C-app-05#108.
- `registry_value(enabled)` parameter (false branch had no production caller) — C-app-05#1.
- `busy_attribute` inlined at its single caller — C-app-03#149.
- `open_minimap` wrapper inlined — C-app-12#41.
- `set_pref` alias deleted (5 callers now `store_set`); `activate_tab` inlined
  at its single caller and deleted — C-app-12#82, C-app-12#88.
- Titlebar: four `data-tauri-drag-region` attributes — C-app-13#19; hidden
  `#patch-pill` span, its SSR assertion and three CSS rules — C-app-13#20.
- CSS: `.md-team-name.theirs` rule (never emitted) — C-app-09#75, C-app-09#76.

### Merges of identical copies / shared helpers

- `settings_store` (pet.rs tests) delegates to the single pub(crate)
  `settings_json` writer in settings/appearance.rs — C-app-08#25, C-app-08#47,
  C-app-11#56.
- Duplicate `img_tag` in pro_detail_tests deleted; builds canonical copy used —
  C-app-01#53, C-app-02#46.
- champs `sleep_ms(u32)` copy deleted; callers use `crate::image::sleep_ms` —
  C-app-05#137, C-app-08#133, C-app-13#40.
- `reply_of` hoisted to module level in data/static_data.rs (`#[cfg(test)]
  pub(crate)`); draft `ready_boots()` reuses it — C-app-07#14.
- DraftHandle `live`/`carry_out_outcome` wrappers deleted; `carry_out` is
  pub(crate) and the board calls it directly — C-app-07#21.
- `current_champ_json` helper in data/champion.rs used by draft Effect::Pick —
  C-app-07#35.
- Board `Inputs::live_tab_visible` now calls `draft::live_tab_shown` — C-app-07#42.
- `ChampionPick` replaced by `companion_core::champs_model::ChampRef` in all
  app files; `pick_json` is a free fn in champion.rs — C-app-04#82.

### Visibility narrowing

- `FetchKey`, `Fetch`, `CollectionState::cached` (already cfg(test)),
  `Finished`, `finish`, `begin_page`, `toggle_show_all`, `run_fetch` narrowed
  to pub(crate) — C-app-08#109, C-app-08#111, C-app-08#112, C-app-08#113.
- `ProfileHandle`, `LiveHost` and `AppState.profile` narrowed together —
  C-app-10#77.

## Bug fixes

- **C-app-01#146** (builds/search.rs): Enter searched with limit 1 and no
  quick-pick exclusion, adding items the grid hides. Fix: `enter_target()`
  picks the first hit not in the highlighted set, over the same
  `DEFAULT_SEARCH_LIMIT` scan the grid uses. Test:
  `enter_skips_a_top_hit_the_quick_pick_already_shows`.
- **C-app-07#138** (live/loading.rs): 999500..=999999 rendered "1000 k". Fix:
  a thousands value rounding to >= 1000 promotes to the millions branch
  ("1.0 M"). Test: `mastery_points_just_below_a_million_promote_to_millions`
  (failed before with left: "1000 k").
- **C-app-09#152** (profile/history/state.rs): `read_detail` mapped any
  non-null answer through `unwrap_or_default()`, caching an empty detail and
  skipping the mirror fallback. Fix: parse failure returns `None` (same as
  null) and falls through. Test:
  `an_unparsable_detail_answer_is_no_detail_not_an_empty_one` (non-object
  answers are the deterministic failing input; object answers never fail the
  tolerant core parser).
- **C-app-11#38** (router.rs): panels referenced `tab-{name}-btn` ids that no
  button rendered. Fix: TabButton renders `id="tab-{name}-btn"`. Covered by
  the existing SSR shell tests (tests/ssr.rs green).
- **C-app-11#69** (settings/appearance.rs): `card_texts` returned one entry so
  `hidden_at(&hidden, 1)` was always false for the pet card. Fix: pet card
  texts (DOM order, reduce via the rendered `reduce_label` clause) are the
  second entry. Test: `the_search_text_of_every_card_is_what_the_card_renders`
  extended to compare the pet card segment; full settings_ssr suite green.
- **C-app-11#72** (settings/appearance.rs): `settings_json` interpolated
  freq/reduce raw; a quote in a stored/imported value produced invalid JSON
  that the next read reset to defaults. Fix: both strings go through
  `serde_json::to_string` (byte-identical for well-formed values). Test:
  `settings_json_escapes_quotes_in_the_string_fields`.
- **C-app-12#148** (state.rs): boot mapped a malformed snapshot to an empty
  store with verdict Initialised while reload treated it as an error. Fix:
  shared `snapshot_entries()` returns Err for non-string-map snapshots; boot
  takes the Failed branch, reload reuses the same helper. Test:
  `a_snapshot_that_is_no_string_map_is_an_error_not_an_empty_store`.
- **C-appt-01#24 / #65** (tests/builds_ssr.rs, tests/champs_ssr.rs): the
  four-language tests used `t()` whose lang-to-en fallback masked missing
  de/es/ko texts. Fix: both read `assets/i18n.json` raw per language code
  (same test names, same key lists).
- **C-appt-01#87** (tests/desktop_shell.rs): CSP test claimed "nothing wider"
  but used `contains`. Fix: parse the `img-src` directive and compare the
  exact token list ('self', data:, the five https hosts).
- **C-appt-01#99** (tests/live_board_ssr.rs): golden replay zipped steps with
  recorded lines unchecked. Fix: `assert_eq!(steps.len(), recorded.len())`
  per case before the zip.
- **C-appt-02#84** (tests/settings_ssr.rs + tests/common/dom_lines.rs):
  `text_of` chained replaces double-decoded entities. Fix: `decode()` made
  pub in dom_lines and used single-pass. Test:
  `text_of_decodes_entities_in_a_single_pass`.
- **C-css-01#9** (assets/overlay-cards.css): `.preview-muted` lines had no
  stroke rule. Fix: added the rule mirroring preview-guide/estimate
  (fill none, stroke var(--muted), width 1).
- **C-css-01#32** (assets/style.css): `var(--bg3)` -> `var(--bg-3)` (hk-chip
  disabled) and `var(--bg-card)` -> `var(--card)` (.mayhem-champ-summary);
  both targets are defined tokens.
- **C-css-01#33** (assets/style.css): core emits `state-chip--success` for
  FAVORED but only `--ok` was styled. Fix: `.state-chip--success` shares the
  `--ok` rule.

## Deleted tests

None deleted outright. Trimmed/renamed where the code they only exercised is
gone (proofs):

- `skill_order_is_keyed_by_champion_and_filtered_by_context` renamed to
  `set_skill_order_is_keyed_by_champion_and_js_ordered`: the reader assertions
  are removed because the reader is deleted; the writer-order assertions
  (production `set_skill_order`) are kept verbatim.
- `a_second_start_is_the_process_that_did_not_create_the_mutex` renamed to
  `the_show_request_is_the_fixed_pipe_message`: the two `second_start`
  assertions tested only the deleted if/else helper; the `is_show_request`
  assertions are kept verbatim.
- `companion_data_dir_is_the_data_root_and_holds_the_webview_profile` renamed
  to `the_webview_profile_lives_under_the_data_root`: the `data_root()`
  equality assertion is removed with the deleted pass-through; the webview
  profile path assertions are kept.

## Skipped

188 rows. Grouped by reason (per-row notes in the TSV):

- **Needs a prime edit in companion-core / backend / ipc / overlay
  (non-owned):** A-core-01#41, A-core-01#118, A-core-01#126, A-core-01#135,
  A-core-02#42, A-core-04#51, A-core-07#35, A-core-11#69, A-core-12#19,
  A-core-12#96, A-coret-02#28, A-coret-02#77, A-i18n-01#4, A-i18n-01#19,
  A-ipc-02#29, A-ipc-02#57, B-be-04#63, B-be-14#65, B-ov-01#143, B-ov-01#151,
  C-app-01#10, C-app-01#134, C-app-01#145, C-app-02#126, C-app-03#73,
  C-app-03#85, C-app-04#46, C-app-05#90, C-app-05#97, C-app-05#105,
  C-app-06#13, C-app-06#44, C-app-06#52, C-app-06#80, C-app-06#89,
  C-app-08#99, C-app-08#100, C-app-08#108, C-app-09#50, C-app-10#88,
  C-app-10#133, C-app-11#16, C-app-11#27, C-app-11#48, C-app-11#50,
  C-app-11#113, C-app-11#115, C-app-11#145, C-app-12#91, C-app-13#41,
  C-app-13#86, C-appt-01#68, C-appt-01#84, and the i18n-key bugs
  C-app-01#7, C-app-01#59, C-app-01#62, C-app-01#138, C-app-01#147,
  C-app-06#100, C-app-06#130, C-app-11#74.
- **Rule 5 (handled centrally / frozen surfaces):** B-be-09#1, B-ov-05#137,
  C-app-05#66, B-sens-02#39, C-app-12#92, C-app-06#41 (needs the
  companion-core live_board golden regenerated; goldens are never-touch here).
- **Not reached in this pass** (app-internal merges/refactors with golden or
  signature risk, or broad test-harness dedups; see TSV notes for the exact
  remaining step): A-coret-01#39, A-ipct-01#17, A-ipct-01#59, B-be-09#40,
  C-app-01#46, C-app-01#49, C-app-01#54, C-app-01#81, C-app-01#104,
  C-app-02#15, C-app-02#22, C-app-02#23, C-app-02#49, C-app-02#61, C-app-02#66,
  C-app-02#67, C-app-02#78, C-app-02#112, C-app-02#124, C-app-02#131,
  C-app-02#135, C-app-03#46, C-app-03#125, C-app-03#129, C-app-03#134,
  C-app-03#143, C-app-04#9, C-app-04#13, C-app-04#65, C-app-04#130,
  C-app-04#150, C-app-05#38, C-app-05#42, C-app-05#45, C-app-05#52,
  C-app-05#54, C-app-05#113, C-app-05#114, C-app-05#145, C-app-06#3,
  C-app-06#6, C-app-06#26, C-app-06#34, C-app-06#36, C-app-06#38, C-app-06#54,
  C-app-06#63, C-app-06#99, C-app-06#107, C-app-06#118, C-app-06#132,
  C-app-06#141, C-app-07#36, C-app-07#44, C-app-07#53, C-app-07#150,
  C-app-08#1, C-app-08#2, C-app-08#7, C-app-08#11, C-app-08#55, C-app-08#140,
  C-app-08#154, C-app-08#158, C-app-08#162, C-app-09#17, C-app-09#18,
  C-app-09#30, C-app-09#51, C-app-09#57, C-app-09#109, C-app-09#110,
  C-app-09#116, C-app-09#128, C-app-10#8, C-app-10#16, C-app-10#98,
  C-app-10#145, C-app-10#146, C-app-10#151, C-app-11#43, C-app-11#51,
  C-app-11#66, C-app-11#87, C-app-11#104, C-app-11#106, C-app-11#144,
  C-app-12#37, C-app-12#39, C-app-12#81, C-app-12#83, C-app-13#8,
  C-app-13#48, C-app-13#54, C-app-13#61, C-app-13#62, C-appt-01#3,
  C-appt-01#11, C-appt-01#39, C-appt-01#47, C-appt-01#60, C-appt-02#8,
  C-appt-02#14, C-appt-02#18, C-appt-02#50, C-appt-02#70, C-appt-02#83.
- **Forbidden or decision-shaped changes:** C-app-05#36 (direct
  percent-encoding dependency is a forbidden manifest change), C-app-08#4
  (tray i18n is a central UI change needing core keys), C-app-13#36 (toast
  single-store merge is a design change across core/state/board),
  C-app-01#8 (desktop digit shortcuts need a desktop-shell keyboard path;
  document eval cannot stream keydown back to Rust).
- **Copies differ in an edge case (rule 3):** C-app-12#63 — runtime
  `refresh_settings` notifies readers (with_model), events copy deliberately
  does not (with_ctx).
- **Rule 4(a) cannot be met (no failing-first unit test exists):**
  C-app-01#156 and C-app-12#155 (the only fix is a console log line; logs are
  dropped without a runtime and have no observable return),
  C-app-03#101 (the dom_tests converter never fires keyboard events and
  handlers do not appear in SSR markup), C-app-09#10 (object parse failure
  is unreachable with the tolerant core Collection parser; non-objects
  already map to NoData).
- **Concurrency design (rule 4c):** C-app-13#99 (flush_errors_since needs
  per-writer tickets) and C-app-13#100 (dropped-drain stranded queue is a
  deliberate DrainGuard tradeoff).
- **Outside owned paths:** C-app-11#9 (CLAUDE.md), C-app-13#47
  (tests/preview/interaction-manifest.js), C-app-12#93 (core PrefStore seam,
  observation only).

## Final checks

All run in `crates/companion-app` with `CARGO_TERM_COLOR=never` and `-j 6`:

- `cargo fmt` — exit 0
- `cargo clippy -j 6 --all-targets -- -D warnings` — exit 0
- `cargo clippy -j 6 --lib --bins -- -D warnings` — exit 0
- `cargo check -j 6 --lib --target wasm32-unknown-unknown` — exit 0
- `cargo test -j 6` — exit 0; 682 passed, 0 failed, 0 ignored across all
  suites (487 lib unit tests plus the integration suites; two suites report
  0 tests by design: the bin target and doc-tests).

Open risks: none known in the landed changes. The skipped i18n-key bugs and
C-app-06#41 still need their companion-core keys/golden handled centrally;
Playwright was not run (per ticket), so the CSS removals (.patch-pill,
.md-team-name.theirs) were verified by searching Rust, JS/eval strings, SSR
tests and Playwright specs for mentions instead.
