# C-app-07 report

Owned files changed (8): `crates/companion-app/src/live/draft/chain_tests.rs`,
`comp.rs`, `lane.rs`, `mod.rs`, `pick_advisor.rs`, `teams.rs`,
`crates/companion-app/src/live/jungle_card.rs`,
`crates/companion-app/src/live/loading.rs`.
Combined git diff stat for these files: 161 insertions, 255 deletions.
No file outside the owned paths was edited; the two output files are the
verdict TSV and this report.

## Done

- `live/draft/chain_tests.rs` — local `in_runtime` deleted; the tests now use
  the canonical `crate::builds::in_runtime` (body compared token for token:
  VirtualDom rebuild, catch_unwind, resume_unwind). Proof: the removed copy
  had no other user in the file; all nine call sites resolve to the shared
  helper of the same crate.
- `live/draft/chain_tests.rs` — local `Answers` backend stub and `wait()`
  deleted; the commands test now builds `crate::champs::test_support::Scripted`
  with `park_first=false` (never parks, records `(cmd.as_str(), args)` in
  `calls` before answering, exactly what the stub's `seen` vector recorded)
  and polls with `wait_immediate as wait`. Its final assertion now reads
  `backend.calls.borrow()`. Unused imports (`RefCell`, `Backend`, `AppEvent`,
  `Stream`) removed.
- `live/draft/chain_tests.rs` — the duplicated timer-clock closure of the two
  timer tests extracted to `timer_clock(&AppState)`; the duplicated setup of
  the two live-recommendation tests (gameflow, champ select, joined meta,
  held generation, parked item wait, pending/empty-waits asserts) extracted to
  `live_rec_parked()` returning state, handle, seq, generation, gates and the
  parked future. The replaced-chain assertions and the paints assertions of
  both tests are unchanged.
- `live/draft/pick_advisor.rs` — `AdvisorHead` deleted; `PickAdvisor` renders
  `super::comp::BlockHead` with the same `data-i18n` keys and label texts,
  followed by the same hint paragraph. Identical markup; `PickAdvisor`
  narrowed to `pub(crate)` (only caller is `draft/mod.rs`).
- `live/draft/mod.rs` — `call_unit()` helper added; `refresh_banner`,
  `refresh_banner_matchup`, `select_banner`, `language_changed`,
  `catalog_changed`, `tick` and the clock loop no longer repeat the
  `Outcome::default()` boilerplate (identical session calls, identical
  empty outcome carried out).
- `live/draft/mod.rs` — `live_tab_shown()` helper (`!document_hidden()` getter
  plus live tab) used by `Inputs::of` and `set_document_hidden`, replacing the
  direct cell read and the duplicated condition.
- `live/draft/mod.rs` — redundant `rec.clone()` in the `Items` branch of
  `issue()` removed (`rec` is owned by the match and moved into the task).
- `live/draft/mod.rs` — visibility: `fetch`/`settle` to `pub(crate)`;
  `catalog_changed`, `language_changed`, `answer`, `check_waits` private
  (callers: this module and its child `chain_tests`, which may see private
  items); `refresh_banner`, `refresh_banner_matchup`, `select_banner`,
  `set_document_hidden`, `pick_suggestion`, `set_log`, `document_hidden`,
  `tick` to `pub(crate)`; `#[cfg(test)]` fields `now_override`/`issued`/
  `item_wait` and `take_item_wait` made private (only `chain_tests` uses
  them). `gameflow`, `champ_select` and `live` stay `pub` because
  `crates/companion-app/tests/live_match_context.rs` calls them.
- `live/draft/comp.rs` — `BlockHead` and `Comp` to `pub(crate)` (callers are
  sibling draft modules and `draft/mod.rs` only).
- `live/draft/lane.rs` — `WrCellView` private (only `lane.rs`), `Lane` and
  `Enemies` to `pub(crate)` (only `draft/mod.rs`).
- `live/draft/teams.rs` — `SquareView`, `PickCard`, `Team` to `pub(crate)`
  (callers: `bans.rs`, `draft/mod.rs`), `CardHead` private (only `teams.rs`).
  `Img` stays `pub`: `draft/mod.rs` re-exports it and `topbar.rs` uses
  `crate::live::draft::Img`.
- `live/jungle_card.rs` — `danger_class`, `pulse_animates`, `card_status`,
  `mia_seconds` private (only this file and its unit tests); `JungleCardHost`
  to `pub(crate)` (only `live/mod.rs`). `card_body`/`CardBody` stay `pub`
  because `crates/companion-app/tests/overlay_ssr.rs` calls `card_body`.
  `jungler_of()` and `is_time_limit()` helpers extracted and used by
  `card_status`, `card_body` and `JungleCardHost`; `mia_seconds` keeps its
  snapshot-level `miaDuration` fallback.
- `live/loading.rs` — module doc no longer cites the removed
  `ui/loading-view.js`; redundant team-order match merged
  (`own == Some(2)` reversed, else `[1, 2]`); dead classes `lv-state` and
  `lv-team--own` removed (repo-wide search: no CSS rule, no Rust/JS string,
  no test or Playwright spec mentions them); `recent_chips` private (only
  `LoadingHost` and in-file tests); `LoadingGate::receive`/`snapshot` to
  `pub(crate)` for `state.rs`; `LoadingHost` to `pub(crate)` (only
  `live/mod.rs`). `LoadingGate` itself stays `pub` because `AppState` exposes
  it in a `pub` signal field.

## Deleted tests

- `an_accepted_snapshot_stays_hidden_until_the_live_switch_is_on`
  (`live/loading.rs`) — findings #139–148. Proof: the test never renders
  `LoadingHost`; its distinctive assertions compute `!accepted || !false`
  and `!accepted || !true` on literals instead of calling the component's
  hidden rule. The product calls it does make (`LoadingGate::receive`,
  `snapshot`) are already asserted by
  `a_newer_revision_wins_and_an_older_one_changes_nothing` in the same file
  (accept, newer revision wins, ended generation rejects, next generation
  accepts). No other test was deleted or weakened.

## Cross

- #21/#22–25: delete `DraftHandle::live` (`live/draft/mod.rs`) after changing
  its callers in `crates/companion-app/tests/live_match_context.rs` (lines
  83, 134, 136: `state.live.live(state, …)` → `state.board.live(state, …)`);
  make `carry_out` `pub(crate)`, delete `carry_out_outcome`, and change
  `crates/companion-app/src/live/board/mod.rs:452` to
  `state.live.carry_out(state, event.draft)`.
- #35: extract one `currentChamp` writer (id + optional name → stored JSON)
  in `crates/companion-app/src/data/champion.rs` next to `pick.to_json()` and
  call it from `draft/mod.rs` `Effect::Pick`, `data/champion.rs` and the core
  script sites; the five sites currently hand-build the same object.
- #36/#38/#40: merge the shared reads of draft `Inputs::of` and board
  `Inputs::of` in `crates/companion-app/src/live/board/mod.rs` (assets
  version guard, prefs region/tier/mode, rec_pos, browse synergies/position,
  lang). The board keeps its extra fields (db, browse_rec/champion,
  builds_champion, board clock). Draft side already exposes `Inputs::of` as
  `pub(crate)`, which the board already calls in its `live()` handler.
- #42: in `crates/companion-app/src/live/board/mod.rs` `Inputs::of`, replace
  `active && !state.live.document_hidden()` with
  `crate::live::draft::live_tab_shown(state)` (helper now exists in owned
  `draft/mod.rs`).
- #44: extract one shared `#[cfg(test)]` clock override used by draft
  `Inputs::of` (`live.now_override`) and board `now_ms()`
  (`board.now_override`) in `crates/companion-app/src/live/board/mod.rs`.
- #53: split `BoardLabels` props for the leaf components in `bans.rs`,
  `plan.rs` and `lobby_scout.rs` so each receives only the labels it paints
  instead of a full clone from `DraftBoard`.
- #14: in `crates/companion-app/src/data/static_data.rs`, raise the test-only
  `reply_of` helper in its `tests` module to `pub(crate)` so
  `chain_tests::ready_boots()` can reuse its `ItemReport` literal (the
  `rows` field still differs and stays local).
- #54 (bridges part): `ADVISOR_KEYS`, `VISIBILITY`, `install_script`,
  `teardown_script`, `advisor_row`, `document_hidden`, `use_advisor_keys`,
  `use_document_visibility` in `crates/companion-app/src/live/draft/bridges.rs`
  can drop `pub` to `pub(crate)`/private once `live/board/bridges.rs` keeps
  using only `use_bridge`/`install_script`/`teardown_script` as it does today.
- #150: narrow the remaining broad `pub` items in
  `crates/companion-app/src/onboarding.rs` and the re-exports in
  `crates/companion-app/src/live/mod.rs` (keep `DraftBoard` pub for
  `tests/live_draft_ssr.rs`).

## Bugs

- #138 (`live/loading.rs`, `mastery_text`): for `mastery_points` in
  999500..=999999 the `>= 1000` branch renders `"1000 k"` instead of promoting
  to millions, because `(points as f64 / 1000.0).round()` yields 1000 while
  the millions branch only starts at 1_000_000.
- No other finding was verified as faulty behaviour suitable for a BUG
  verdict: the MIA-danger divergence (#82), the KDA tie rounding (#133) and
  the loading-stat divergences (#114/#119/#128) are documented differences
  from the core counterparts, recorded as RULE verdicts, because fixing them
  changes displayed behaviour and is out of scope for this ticket.

## Checks for the orchestrator

- `cargo fmt --all -- --check` (app workspace) — the edits were made by hand
  without a formatter; `ready_boots`/helper layouts may need `cargo fmt`.
- `cd crates/companion-app && cargo clippy --all-targets --all-features -- -D warnings`
  — watch for unused imports after the visibility changes (chain_tests
  imports were pruned by hand) and for visibility lints on the narrowed
  components/methods.
- `cd crates/companion-app && cargo test` — in particular the draft
  `chain_tests` (shared `in_runtime`/`Scripted`, extracted helpers,
  live-recommendation tests), the jungle card tests in `jungle_card.rs` and
  the loading tests in `loading.rs` (one test deleted, see above).
- Integration tests that pin the kept-public surface:
  `cargo test --test live_match_context --test live_draft_ssr --test overlay_ssr`
  (app workspace) — `gameflow`/`live`/`DraftBoard`/`card_body` were
  deliberately left `pub` for them.
- `npm run verify` will re-check the two removed loading classes
  (`lv-state`, `lv-team--own`) against the Playwright suite; repo-wide search
  found no spec or test referencing them.
