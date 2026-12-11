# C-appt-02 report

Owned files edited (5 of 8; `overlay_preview.rs`, `settings_backup.rs`, `settings_ssr.rs` needed no edit):
`overlay_chains.rs` (+53/-86), `overlay_ssr.rs` (+69/-152), `settings_game_config.rs` (+11/-16),
`ssr.rs` (+8/-13), `theme_tokens.rs` (+1/-1). Total +142/-268 (git diff --numstat, read-only).
No test was deleted or weakened; no file outside the owned paths was edited.

## Done

- `crates/companion-app/tests/overlay_chains.rs` — `Held<T>` (was `Wait(Slot)` + `WaitFlush(Slot2)`):
  one generic held-answer future replaces both wrappers and both await sites (Script::invoke,
  FakeHost::flush). Proof: grep for `Wait(`/`WaitFlush` in the file returns nothing; poll does
  `take()` on the slot exactly as both old impls did, output type is the slot's type parameter.
- `overlay_chains.rs` — `Script::settle_held(command, reply)`: replaces the two held-check +
  settle blocks (settle-master, settle-ls). The held boolean is bound before settling, so no
  borrow is live across `settle`.
- `overlay_chains.rs` — `op_reply(op, fallback)`: replaces the four reply constructions
  (settle-master passes `op["value"].clone()`, the other three pass `Value::Null`, exactly the
  old per-site fallbacks); error branch unchanged.
- `overlay_chains.rs` — `accept_default_master(host)`: replaces the hand-written
  `{enabled:true, revision:0}` accept in `bound_host`, both `spec.get("control")` branches of the
  controls replay, and the loadscreen replay. The snapshot branch keeps its second accept as a
  separate `modify`, same final state (no observer between the two modifies). The backend-answer
  payload at "get_overlay_control" is not an accept and was left alone.
- `overlay_chains.rs` + `settings_game_config.rs` — `lang_of` deleted (4 + 2 call sites); sites
  now call `Lang::from_code(...).expect(...)` with the same expect messages. Proof: no `lang_of(`
  remains in either file.
- `overlay_chains.rs` — heal-relic test (`the_heal_relic_switch_takes_the_snapshot_the_backend_answers_with`):
  the loop over `[Some(true), Some(true), Some(true)]` with its first-iteration-only assertion is
  unrolled (first spawn + direct assert, then two more spawns); the final 3-call and
  error/log assertions are unchanged.
- `crates/companion-app/tests/overlay_ssr.rs` — `mod dom_lines` included (same `#[path]` pattern
  as live_board_ssr/live_draft_ssr); local `lines_of(Value)` deleted, all 4 call sites plus the
  two golden text-list collects (every-card test, language-switch test) now use
  `dom_lines::strings(&golden(...))`, token-identical body (same expect messages). Local
  `compare()` deliberately kept: it reports the *actual* slice 3 lines back, common's reports the
  *expected* slice 4 lines back, and its signature differs (finding #48, partial).
- `overlay_ssr.rs` — `golden_case(id)` helper: parses `overlay_cards.json` once per call site
  helper; `golden(id)` delegates (`golden_case(id)["result"].clone()`), `preview_page` uses
  `golden_case(id)` instead of its own parse+find block. Returned values identical.
- `overlay_ssr.rs` — `preview_page(id) -> Vec<String>` became `preview_page(id)`: it always
  returned `Vec::new()` and its only caller (`the_populated_preview_renders_the_dom_of_the_old_page`)
  discarded the value. Proof: grep shows the single call site as a statement.
- `overlay_ssr.rs` — `find_first(nodes, pred)` generic depth-first search now backs `find_node`,
  `find_class`, `find_row` and `field_input` with their original predicates (including
  find_class's `split(' ')`); traversal order (element checked before children, document order)
  matches the removed hand-written walks. Collect-style walks (radios, card_texts collect,
  illustration walk, input count, language-switch trace/walk) were kept: they accumulate,
  early-return at cards, or visit text nodes, so a plain find-helper does not cover them.
- `overlay_ssr.rs` — `host_lines()`: inner `find` closure deleted; uses `find_node`.
- `overlay_ssr.rs` — `assert_translated(catalog, key)` replaces the identical
  translated-nonempty loop at 4 sites (W2 keys, preview-grammar keys, card keys, feature keys).
  The separate `t(key, lang) != key` loops in the first two tests are unchanged.
- `overlay_ssr.rs` — `relic_fixture(status, revision, reason)` replaces both inline relic
  builders ("off"/0/null in `bound_without_speech`, "waiting"/3/"not_foreground" in the
  tracker-availability test); the redundant `tracker["revision"] = json!(5)` line (literal
  already 5) removed and the binding de-mutated (only mutation of `tracker`).
- `overlay_ssr.rs` — jungle-minute test: hand `match lang { de/es/ko/_ }` replaced by
  `Lang::from_code(lang).unwrap_or(Lang::En)`; identical for en/de/es/ko and for unknown codes.
- `crates/companion-app/tests/settings_game_config.rs` — header and golden-file expect message
  no longer cite `tools/oracle/cases/settings.mjs` / `node tools/oracle/run.mjs` (both verified
  absent on disk); the recorded-behaviour provenance and the golden path are unchanged.
- `settings_game_config.rs` — `got_relang` uses `lang.code()` instead of reverse-searching
  `["en","de","fr","ko","es"]` via `Lang::from_code`; `Lang::code` covers all five variants with
  the same strings (i18n.rs:51).
- `crates/companion-app/tests/ssr.rs` — tab-panel loop in `ssr_renders_the_shell_hulls` now
  expects the exact per-tab class scoped by panel id: live = `tab-panel active dashboard-grid`
  (src/router.rs `TabPanel` appends ` dashboard-grid` for Live), others = `tab-panel`, checked as
  `class="{class}" id="tab-{tab}"`. The old live marker `class="tab-panel active"` is not a
  substring of the rendered `class="tab-panel active dashboard-grid"`.
- `crates/companion-app/tests/theme_tokens.rs` — header no longer carries "Ticket 78, gaps
  55–60:" (rule 9). The `ui/tests/theme-tokens.test.mjs` provenance sentence was retained
  (rule 3 exemption).

## Deleted tests

none

## Cross

- #3/#4/#10 (`in_runtime` copies in builds/mod.rs `#[cfg(test)] pub(crate)`, state.rs tests,
  live/draft/chain_tests.rs, overlay_chains.rs): make the canonical copy reachable from
  integration tests by gating it `#[cfg(any(test, feature = "test-support"))]` behind a
  `test-support` feature of companion-app (definition site `crates/companion-app/src/builds/mod.rs:92`,
  feature declaration in `crates/companion-app/Cargo.toml` — both outside owned paths; Cargo.toml
  is additionally a never-touch file in rule 5, so this needs central handling). Then delete the
  three private copies and call `companion_app::builds::in_runtime` (adjusting visibility of the
  `builds` module if needed).
- #8/#12/#50/#53 (jungle/relic fixture builders in overlay_chains.rs `default_jungle`/`relic` and
  overlay_ssr.rs inline snapshots): add `default_jungle()`/`relic(status, revision)` to
  `crates/companion-app/tests/common/` (e.g. a new `fixtures.rs` included via `#[path]`, or into
  `preview_support.rs`) and call from both files. Note overlay_ssr's other jungle literals are
  *not* the default shape (enabled=true/heatmap=false/lost=20; time_limit/activeUntilMinute=15)
  and would need field overrides on the returned Value, as overlay_chains already does.
- #14 (golden loader family: overlay_chains `golden_cases(prefix)`, overlay_ssr `golden_case(id)`,
  live_board/live_draft `golden()`, champs_trends `golden_cases()`): add one loader to
  `tests/common/` parameterized by file+prefix/id, modelled on
  `companion-overlay/tests/common/helpers.rs:76 golden_cases(path, module)`. Signatures differ
  today (prefix-filter vs exact id vs whole list), and two of the files are not owned.
- #18 (poll drivers: overlay_chains `Tasks::run` vs state.rs FakeHost polling): unify only
  together with #3's test-support export; drivers differ (multi-future retain up to 32 passes vs
  single-future/step polling), so parameters for max passes/future count would be needed.
  `crates/companion-app/src/state.rs` is outside owned paths.
- #70/#73 (settings_backup vs settings_game_config harnesses): a shared harness belongs in
  `tests/common/` (outside owned). The two fakes are not identical (`Gate` released by flag vs
  `YieldOnce` pending-once; different Backend answer shapes), so only the poll/step helper and
  the Recorder shape are shareable without behavior change.
- #83 (settings context harness in settings_ssr `with_context` vs overlay_ssr `panel`): add a
  parameterized context mount to `tests/common/ssr_render.rs` or a new common module (outside
  owned) providing state+prefs snapshot+log+SettingsSignals with optional ScaleOverride and
  optional AppHost/setup closure; the two current helpers differ in exactly those two respects.
- Residual (no finding row, noted for completeness): `builds_ssr.rs` (not owned) still carries its
  own `item_rows()`/`meta()`; its `meta()` lists three champions (131/222/103) vs
  preview_support's one (131), so it is not a token-identical copy of the common one.

## Bugs

- #84 (`crates/companion-app/tests/settings_ssr.rs`, `text_of`): the chained
  `replace("&#38;", "&").replace("&amp;", "&").replace("&#60;", "<")...` double-decodes.
  Trigger: rendered text containing a literal entity-like string, e.g. the text `&lt;`, which
  dioxus-ssr emits as `&amp;lt;`; `text_of` reduces it first to `&lt;`, then to `<` (same for
  `&#38;lt;`, `&amp;#60;` etc.). Effect: the card-text comparison
  (`the_search_text_of_every_card_is_what_the_card_renders`) compares against `<` instead of
  `&lt;`, so it can pass or fail for the wrong reason on such text. Not implemented here
  (rule 4); a one-pass decoder already exists as `decode()` in
  `crates/companion-app/tests/common/dom_lines.rs` (private there) and could be reused by
  making it `pub` from that common file (outside owned paths).

## Checks for the orchestrator

- Run the app-crate test gates (`cargo fmt --check`, clippy `-D warnings`, `cargo test` in the
  companion-app workspace), in particular the five edited test binaries:
  `overlay_chains`, `overlay_ssr`, `settings_game_config`, `ssr`, `theme_tokens`.
  Watch specifically for: (a) unused-import/unused-mut warnings around the
  `Held<T>`/`Slot2` change, the de-mutated `tracker`, and the new `mod dom_lines` include in
  overlay_ssr (dead-code allowance comes from that file's own inner attribute, as in the other
  tests that include it); (b) the `find_first` recursion through `&pred` in overlay_ssr;
  (c) ssr.rs `ssr_renders_the_shell_hulls`, whose new assertion assumes dioxus-ssr emits
  attributes in declaration order (`class` before `id` on the TabPanel div, as other tests in
  this repo already rely on for contiguous-attribute assertions) — if attribute order differs,
  fall back to the unscoped exact-class contains.
- No snapshot/golden files were touched; no product code was changed, so no fixture
  regeneration is expected. `npm run verify` is unaffected except through the Rust test results.
- Findings left as RULE/NOCHANGE/CROSS are listed per-row in
  `.scratch/cleanup-audit/r2/verdicts/C-appt-02.tsv` (102 lines: 18 DONE, 6 ALREADY, 3 FALSE,
  47 DUP, 14 RULE, 7 CROSS, 6 NOCHANGE, 1 BUG).
