# B-bet-01 — backend test files (`crates/companion-backend/tests/`)

All 31 findings verified against the current code (repo-wide searches over
all six crates' `src`/`tests`, `tools/`, `scripts/`, `docs/`). Edits only in
owned paths. No builds/tests/linters were run (per ticket rule 10).

## Done

- **#4 (docs, `contract.rs`)** — `COMMAND_COUNT` doc no longer cites the
  deleted `src-tauri/src/main.rs`; `MOCK_ONLY` doc no longer says "the Tauri
  app version"; the list test renamed from
  `the_command_list_is_the_one_the_tauri_shell_registers` to
  `every_command_is_listed_exactly_once`; the fixture doc now states
  `mock-command-args.json` is a checked-in frozen export whose generator is
  no longer in the repo (verified: no `tools/oracle/` directory exists).
- **#5 (duplication, `contract.rs`)** — `buffered()` now delegates to
  `buffered_events()` and maps to names; the single poll/filter loop (with
  the `EventName::Status` skip) remains only in `buffered_events()`. The two
  bodies were identical apart from the collected projection; the one
  `buffered()` caller is unchanged.
- **#6 (quality, `contract.rs`)** — verified: the eight `NOT_EXECUTED`
  commands are eight of the 23 `ACCEPTS_EMPTY_ARGUMENTS` entries and were
  skipped before any check. The empty-arguments test now asserts, for each
  skipped command, membership in `ACCEPTS_EMPTY_ARGUMENTS` and that
  `command_args::bind(cmd, {})` succeeds, without executing it (no
  `game.cfg` write, no network).
- **#12 (docs, `item_freshness.rs`)** — header no longer cites
  `tools/oracle/cases/overlay_next_buy.mjs` (directory does not exist); the
  golden file in `companion-core/tests/golden/` remains the cited record.
- **#15 (obsolete, `log_filter.rs`)** — verified: no product code builds
  the old shell-default string; the host builds
  `off,companion_app=info,overlay_child=info,{LOG_DIRECTIVE}`
  (`crates/companion-app/src/desktop/host.rs:329-333`). The test now runs
  `delivered(LOG_DIRECTIVE)` (product constant
  `companion_backend::LOG_DIRECTIVE`) asserting `(3, 0)`; `shell_default()`
  and the old-default test are deleted (see Deleted tests).
- **#17 (docs, `paths.rs`)** — header ticket number removed (rule 9).
- **#20 (dead code, `static_data.rs`)** — `FakeFetch.count` was written on
  every request and never read (repo-wide grep: only field, initializer,
  increment). Field, initializer, increment and the unused
  `AtomicUsize`/`Ordering` import removed; `hits()` records every request.
- **#22 (docs, `static_data.rs`)** — header rewritten: it described only
  the original four cases; it now lists the coverage the file has (cache,
  fallback, host refusal, manifest window/backoff, evidence revalidation,
  pinned loads, status replies, golden match). Ticket numbers removed.
- **#23 (docs, `static_data.rs`)** — test renamed to
  `item_db_from_the_fixture_matches_the_golden`; the three
  "Ticket 78, gap NN" comment prefixes removed. Historical `ui/shared.js`
  provenance citations left (rule 3: no mass-edit of provenance).
- **#25 (duplication, `static_data.rs`)** — early tests that hand-built
  temp directories now use the existing `temp_dir(name)` helper:
  `cache_hit_does_not_fetch_again`,
  `missing_current_version_falls_back_to_the_previous_one`,
  `foreign_host_and_plain_http_are_refused`,
  `item_db_from_the_fixture_matches_the_golden`,
  `a_new_manifest_version_loads_the_new_documents`,
  `meta_of_the_real_runes`. The repeated three-line `meta_files` insertion
  loop remains (identical idiom over the existing `meta_files()` helper).
- **#27 (duplication, `static_data.rs`)** — new helper
  `concurrent_manifest_calls(files)` runs the two concurrent
  `VersionsCache::versions` calls against a `Yielding` fetch and returns
  `(first.ok(), second.ok(), hits)`; both tests kept as separate tests with
  their own assertions (success equality / both-failure), per the finding
  ("not merged into one test").
- **#28 (duplication, `static_data.rs`)** — `VERSIONS_URL` moved to the top
  constants; all `"https://ddragon.leagueoflegends.com/api/versions.json".to_owned()`
  literals replaced by `VERSIONS_URL.to_owned()` (grep: exactly one
  definition and one literal occurrence remain — the definition itself).
- **#29 (duplication, `static_data.rs`)** —
  `missing_current_version_falls_back_to_the_previous_one` now starts from
  `rollout_files(&fixture)` instead of re-inserting the versions list and
  the 404 item entry; its item assertion stays (it drives `item_db`, the
  rollout helper's other callers drive `item_db_load`).
- **#31 (duplication, `storage.rs`)** — hand-built `temp_db()` path
  replaced by `tempfile::tempdir()` (already a dev-dependency; used by
  `contract.rs`/`catalog_args.rs` in the same crate). Both tests use
  `dir.path().join("state.sqlite3")`; the guard cleans up on drop, so the
  `remove_file` calls went with the helper.

## Deleted tests

- `the_old_default_dropped_them` (`log_filter.rs`) — rule 6(c): it calls no
  product code at all; it feeds a literal filter string
  (`"off,lol_companion=info,lol_companion::game_config=warn"`, built by no
  product code) to `EnvFilter` and asserts the library drops the lines.
  Proof: grep for that string and for `shell_default` in `crates/` shows
  only the deleted test file; the product default is built in
  `companion-app/src/desktop/host.rs:329-333` from `LOG_DIRECTIVE`, which
  the surviving test now pins directly.
- No other tests deleted. (#15's surviving test was rewritten, not
  deleted: `the_shell_default_lets_backend_info_lines_through` →
  `the_directive_lets_backend_info_lines_through` over `LOG_DIRECTIVE`.)

## Cross

- **#1/#3 (`catalog_args`, `CatalogCall`)** — verified true: repo-wide grep
  finds `catalog_args`/`CatalogCall` only at their definition
  (`crates/companion-backend/src/command_args.rs:301-325`, whose own doc
  says "Kept for the catalog-args tests") and in
  `crates/companion-backend/tests/catalog_args.rs`. Production binds through
  `command_args::bind` + `CatalogArgs` (`Call::GetItemDb(CatalogArgs)`), and
  the overlay pipe dispatches through `Backend::invoke`
  (`crates/companion-overlay/src/backend_pipe.rs:46`). Exact change for the
  owner of `command_args.rs`: delete `CatalogCall` and `catalog_args` there;
  then in `tests/catalog_args.rs` delete the four binder-only tests
  (`the_status_flag_binds_omitted_null_false_and_true`,
  `the_fallback_flag_is_checked_after_the_status_flag`,
  `a_status_flag_of_another_type_is_an_argument_error`,
  `a_wrong_locale_is_named_before_a_wrong_status_flag`), the `call()`
  helper and the `catalog_args`/`CatalogCall` import, and repoint
  `the_in_process_backend_refuses_the_same_arguments_with_the_same_text`
  at explicit expected error strings (its inputs already enumerate the
  wrong-typed cases; `contract.rs` covers the bind path for these commands
  via `valid_args`/`assert_name_is_bound`).

## Bugs

None verified. (#6 was a test-coverage gap, fixed above; it is not faulty
product behavior.)

## Checks for the orchestrator

- `cargo test` for the `companion-backend` test binaries `contract`,
  `static_data`, `storage`, `log_filter`, `paths`, `item_freshness`
  (in particular: the new NOT_EXECUTED bind assertions in
  `every_command_with_empty_arguments_gives_a_result_or_an_argument_error`;
  `delivered(LOG_DIRECTIVE) == (3, 0)` in `log_filter`;
  `tempfile::tempdir` paths in `storage.rs`).
- `cargo fmt --check` / `clippy -D warnings` on the touched test files
  (no compile was run here, per ticket rule 10): watch for formatting of
  the `concurrent_manifest_calls` signature and the replaced
  `VERSIONS_URL.to_owned()` call sites, and for any now-unused import
  (verified by grep: `AtomicUsize`/`Ordering` gone from `static_data.rs`
  only where they were exclusively the `count` field's).
- Confirm no `docs/` table or Playwright spec pins the renamed test
  `the_command_list_is_the_one_the_tauri_shell_registers` (grep found no
  reference outside `contract.rs`).
