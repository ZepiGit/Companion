# W2-A report: one home for the JavaScript-semantics helpers in companion-core

New module `crates/companion-core/src/js_value.rs` (declared `pub(crate)` in
`lib.rs`), holding `is_js_whitespace`, `js_trim`, `truthy`, `truthy_opt`,
`number`, `number_simple_opt`, `js_string` and `js_string_opt`, plus table
unit tests per function over null/bool/0/-0.0/big-int/""/" "/"0"/"abc"/" 12 "/
"0x10"/"1e3"/"Infinity"/[]/[1]/{}/missing. NaN cannot occur in a
`serde_json::Value`, so no truthiness row carries it; NaN results are asserted
with `is_nan`. Where a body deviates from JS (`number_simple_opt` Rust-parse
reading, `-0` from `js_number_string`), the test comment says the body wins.

Existing files under `crates/companion-core/src`: 25 files, +61/-387 lines
(`git diff --shortstat` scoped to the owned paths; other workers' changes in
the shared tree sit outside it). New `js_value.rs`: +366 lines including tests.

## Truthiness (`truthy` / `truthy_opt`)

Merged into `js_value::truthy` (`&Value`): `builds_model::truthy`,
`rec_model/js::truthy` (was a delegating wrapper), `draft::js_truthy`,
`items::js_truthy`, `overlay/next_buy::js_truthy`, `overlay/skills::js_truthy`,
`overlay/timeline::js_truthy`, `overlay_cards/preview::truthy`,
`trends/view::truthy`, and the inline closure in `trends/page.rs`
(`answers_the_request`). The copies split into two textual subgroups — with
(`draft`, `items`, `timeline`) and without (`builds_model`, `next_buy`,
`skills`, `preview`, `trends/view`, `trends/page`) an `!is_nan()` guard on the
number arm — but they are indistinguishable on every `serde_json::Value`
(a `Number` is never NaN and `as_f64` is always `Some`), so they are one group
on the actual input domain; the central copy keeps the JS-faithful guard
(NaN is falsy in JS). No caller-visible change.

Merged into `js_value::truthy_opt` (`Option<&Value>`, `None` -> false):
`draft_board/session::truthy` (kept as a file-local alias import),
`live_board/panel::truthy` (`pub(crate)` re-export alias), `live_board/board::truthy`
(wrapper deleted; its three callers now say `panel::truthy`),
`overlay/augments::truthy` (callers renamed).

Not copies, left alone: `draft/live_matchup::truthy_field` (returns
`Option<&Value>`) and `trends/page::truthy_str` (returns `Option<&str>`).

## Number coercion (`number` / `number_simple_opt`)

Full JS `Number(value)` merged into `js_value::number` (with its private
`string_to_number`): the only copy was `draft::js_number` (+ `is_js_space` trim
inside `string_to_number`). Callers in `draft.rs` renamed (`js_number` ->
`number`, `js_truthy` -> `truthy`); `draft/live_matchup.rs` now imports
`{js_string, truthy}` from `js_value` directly. Array semantics preserved:
`[]` -> 0, `[5]` -> 5 via the `js_string` join; `"0x10"` -> 16; `"inf"` -> NaN.

Simple Rust-parse group merged into `js_value::number_simple_opt`
(`Option<&Value>`): `live_board/mayhem::number`, `rec_model/matchups::number`,
`trends/view::js_number`. The three bodies were equivalent (missing -> NaN,
null/bool coerce, Rust `trim` + `parse`, empty string -> 0, array/object ->
NaN). This reading deliberately differs from `js_value::number` on `"0x10"`
(NaN), `"inf"`/`"Infinity"` (infinite), arrays (NaN) and the U+FEFF/U+0085
trim edge; the doc on `number_simple_opt` spells that out.

Stayed, with a one-line `Unlike js_value::...` comment naming the exact input:

- `items::js_number` (`&Value`): `"Infinity"`/`"inf"` are NaN (charset check,
  no letters) where `number_simple_opt` parses them to infinity; also arrays
  are NaN rather than the full-`number` join reading.
- `draft_board/banner::js_number` (`Option<&Value>`): `true` is NaN (not 1)
  and `""`/`" "` are NaN (not 0) — it has no bool arm and no empty-string arm.
- `draft_board/session::js_num` (`Option<&Value>`, found beyond the ticket's
  rg pattern): `[]` is 0 and `[x]` recurses (`[5]` -> 5), where
  `number_simple_opt` gives NaN for every array.

Not `Number()` copies, untouched: `trends/view::number` and
`overlay/minimap_layer::number` (both -> `Option<f64>`, `as_f64` only),
`trends::number(f64)` (pub API), `relative_time::number(u64, Lang)`.
Formatting family untouched per step 5: `format::js_number_string`,
`overlay/callouts::js_number(f64) -> String`,
`overlay/minimap_layer::js_number(f64) -> Value`,
`overlay_cards/loadscreen::js_number(f64) -> String`.

## String coercion (`js_string` / `js_string_opt`)

Merged into `js_value::js_string`: `draft::js_string` and
`settings_model::js_string`. Their number arms differed textually
(`unwrap_or(NaN)` vs `unwrap_or_else(|| number.to_string())`) but not on any
`serde_json::Number` (`as_f64` is always `Some`); the central copy uses the
draft form. `settings_model::js_string` remains as a delegating `pub` wrapper,
so `companion_core::settings_model::js_string` (companion-app, core tests)
keeps working.

Merged into `js_value::js_string_opt` (`None` -> `"undefined"`):
`draft_board/session::template` (kept as a file-local alias import; callers
and `joined` unchanged).

Stayed, with comment: `trends/view::js_string` (`Option<&Value>`) — arrays and
objects also read as `"undefined"` there, where `js_string_opt` gives `"1"` /
`"[object Object]"` (exact differing inputs `[1]` and `{}`).

Surveyed non-copies, left untouched: `rec_model/js::js_text` and
`live_board/panel::text_of` — for arrays/objects they emit JSON text
(`other.to_string()`), not the JS `String()` join/`[object Object]` reading,
and they serve id/text joins under different names.

## Whitespace / trim (`is_js_whitespace` / `js_trim`)

Merged into `js_value::is_js_whitespace` + `js_trim`: `context::is_js_whitespace`
(now a `pub(crate)` re-export; callers in `builds_model*`/`i18n` unchanged),
`profile_overview::is_js_space` + `js_trim`, `draft::is_js_space`,
`settings_model::js_trim`, `overlay/augments::js_trim`, and the inline
predicate in `profile::strip_js_whitespace`. The `draft`/`settings_model`
predicate (`is_whitespace` minus U+0085 plus U+FEFF) is extensionally the
ECMAScript set (Rust's `White_Space` table minus U+0085 plus U+FEFF), and the
explicit lists in `context`/`profile_overview`/`augments`/`profile` spell the
same set, so all five were one group. `profile_overview::js_trim` remains as a
delegating `pub` wrapper, so `companion_core::profile_overview::js_trim`
(companion-app) keeps working; its existing unit test passes through it.

## Public-path preservation

- `pub(crate)` re-exports at old paths: `builds_model::truthy`,
  `context::is_js_whitespace`, `live_board::panel::truthy`,
  `overlay::timeline::js_truthy`, `rec_model::js::truthy`.
- Delegating `pub` wrappers (the module is `pub(crate)` per the ticket, so the
  old public paths are kept as wrappers rather than widened re-exports):
  `profile_overview::js_trim`, `settings_model::js_string`.
- Private copies' callers were renamed to the central names (draft, items/db,
  items/import, mayhem, matchups, trends/view, augments, skills, next_buy,
  preview, board, live_matchup); post-edit searches confirm no `fn js_truthy`,
  `fn is_js_space` or stale `super::js_truthy`/`super::js_number` import
  remains in `companion-core/src`. Remaining `js_truthy` tokens are the
  timeline re-export and its one caller in `overlay/minimap_layer.rs`.

Skipped: nothing from the ticket's rg list. Outside the owned paths,
`crates/companion-app/src/data/builds.rs` carries its own identical `truthy`
copy; merging it needs a ticket in the app crate's workspace.

## Checks for the orchestrator

No builds/tests were run here (per ticket). Suggested, in order:
`cargo test -p companion-core` (new `js_value` unit tests plus the golden
suites that pin the moved helpers: draft, items, settings_model, trends_view,
profile, overlay_*), then the full rust gates (`scripts/gates.sh rust`:
fmt --check, clippy -D warnings in both workspaces, tests), which also cover
companion-app's external uses of `profile_overview::js_trim` and
`settings_model::js_string`.
