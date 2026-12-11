# D-round — one JS-faithful `js_round` everywhere

## Analysis

### Owned paths (determined before editing)

Every file that defined, inlined, or should call a JS-style rounding helper, found by
searching `fn js_round|fn round_half|Math.round` and `+ 0.5).floor` / `value - floor >= 0.5`
across all crates' `src` + `tests` (line numbers below are pre-change):

- `crates/companion-core/src/js_value.rs` — canonical home (no public `js_round` existed;
  `format.rs` has `js_number_string`/`js_fixed` only, verified by listing its `pub fn`s)
- `crates/companion-core/src/lib.rs` — one-line re-export, required so `companion-overlay`
  can reach the function (`js_value` is `pub(crate)`, lib.rs:21 pre-change)
- `crates/companion-core/src/draft_board/session.rs`, `.../overlay/jungler.rs`,
  `.../overlay/loadscreen.rs`, `.../overlay/next_buy.rs`, `.../overlay/panels.rs`,
  `.../overlay/timeline.rs`, `.../overlay/augments.rs` (`round2`),
  `.../overlay/item_diff/view.rs` (`whole`), `.../overlay/minimap_tool.rs` (`rounded_text`),
  `.../trends/layout.rs`, `.../pet.rs` (inline), `.../shell.rs` (`autoscale_zoom`)
- `crates/companion-overlay/src/layout.rs`
- `crates/companion-overlay/tests/panel_augment_badges.rs` — test-local copy (see Done)

No `js_round`/`round_half` exists in `companion-ipc`, `companion-backend`, `companion-win`,
or `companion-app` Rust code. The `Math.round` strings in `companion-app` (`pet.rs:2074`,
`theme.rs:143`, `champs/trends/mod.rs:111`) are JavaScript running in the page, not Rust
copies, and stay untouched.

### Definitions found — three semantics

| Copy | Pre-change location | Body |
|---|---|---|
| A `(x+0.5).floor()` | `draft_board/session.rs:619`, `overlay/loadscreen.rs:64`, `overlay/next_buy.rs:240`, `companion-overlay/layout.rs:95` (explicit NaN guard first), inline `overlay/item_diff/view.rs:248` (`whole`), inline `pet.rs:632`, test copy `companion-overlay/tests/panel_augment_badges.rs:1975` | `(value + 0.5).floor()` |
| B floor-based | `overlay/timeline.rs:414`, `trends/layout.rs:72`, inline `overlay/minimap_tool.rs:211` (`rounded_text`) | `floor + 1 if x - floor >= 0.5 else floor` |
| C `f64::round` | `overlay/jungler.rs:84` (`value.round()`), `overlay/panels.rs:136` (NaN guard, then `value.round()`), `overlay/augments.rs:36` as `round2` = `(value*100).round()/100` | half away from zero |

Exact results per semantics (JS column is the required `Math.round`):

| Input | A `(x+.5).floor()` | B floor-based | C `f64::round` | JS `Math.round` |
|---|---|---|---|---|
| `2.5` | 3 | 3 | 3 | 3 |
| `-2.5` | -2 | -2 | **-3** | -2 |
| `0.5` | 1 | 1 | 1 | 1 |
| `-0.5` | +0 | +0 | **-1** | -0 |
| `-0.4` | +0 | +0 | -0 | -0 |
| `NaN` | NaN | NaN | NaN | NaN |
| `+Inf` / `-Inf` | ±Inf | ±Inf | ±Inf | ±Inf |
| `1e20` | 1e20 | 1e20 | 1e20 | 1e20 |
| `-0.0` | **+0** | -0 | -0 | -0 |
| `0.49999999999999994` | **1** (the addition rounds to 1.0) | 0 | 0 | 0 |

So C differs from JS exactly at negative halves; A additionally fails the largest double
below a half and loses the sign of `-0.0`/negative-zero results; B differs only in the
sign of a zero result for `-0.5 <= x < 0`. For `x >= 0` all three agree with JS except A's
just-below-a-half case.

### `.round()` sites that port `Math.round` (switched FCA → canonical)

- `overlay/panels.rs:136` and `overlay/jungler.rs:84` — the `js_round` wrappers above
  (their doc comments claim JS `Math.round` while calling `f64::round`).
- `overlay/augments.rs:34-36` — doc says "`Math.round(value * 100) / 100`, the rounding
  every metric goes through" (module doc :12 repeats it) but body was `(value*100).round()/100`.
- `shell.rs:221` — `autoscale_zoom` transcribes the JS `fit()` formula whose literal JS is
  `Math.round(Math.min(2, w/1080, z) * 100) / 100` (`companion-app/src/theme.rs:143`, and
  its comment at :138 says `autoscale_zoom` pins that formula). Body was `.round()`.

### `.round()` sites deliberately NOT touched (no `Math.round` claim; ticket step 6)

- `profile.rs:124,463,473` (win-rate percents from counts), `profile_pool.rs:210,371`,
  `profile_history/gold.rs:32,41`, `perf.rs:159`, `row.rs:311,317` — "rounded percent" /
  per-minute rates, no Math.round claim.
- `live_board/next_buy.rs:205,237` — `progress`/`pct` clamped to `[0,100]` before `.round()`, no claim.
- `overlay_cards/jungle.rs:360` (confidence), `:708` (proposal rect), `overlay_cards/preview.rs:541` — no claim.
- `trends/chart.rs:205` `coord` — doc says "two decimals at most", no Math.round claim.
- `rec_model/js.rs:39` `locale_number` — at-most-three-digits `toLocaleString` reading, not Math.round.
- `overlay/jungler_page.rs:910-911` canvas size × dpr `.max(1.0)`, `overlay/relics.rs:336`
  (comment: "Native rounding to whole physical pixels"), `companion-overlay/minimap.rs:147-148`
  (comment: window on whole physical pixels), `panels/heatmap.rs:41-42,83`,
  `panels/item_diff_scoreboard.rs:90,95,97` (inputs are `d.abs()`/values, no claim) and
  `:154-155` (egui pixel snapping), `panels/jungler.rs:546-549`, `panels/loadscreen.rs:346`,
  `theme.rs:390` (alpha byte conversions) — egui/canvas snapping or byte conversion, no JS origin claimed.
- `pet.rs:392` `nearest_walkable` steps — cites `ui/pet.js:281` but makes no Math.round claim;
  argument is a positive search radius. Left untouched (flagged in Needs the orchestrator).
- `format.rs` `js_fixed` (JS `toFixed`, ticket step 6) and `profile.rs:971`
  `round_shortest_half_up` (ICU shortest-decimal rounding) — different functions, untouched.

### Per-switched-site negative-half reachability and golden coverage (ticket step 4)

No golden/snapshot file was edited. Line numbers pre-change.

| Site | Can the input be a negative half? | Covering golden / test |
|---|---|---|
| `draft_board/session.rs:1539` timer `(deadline-now)/1000`, then `.max(0.0)` + `as u64` | Yes (past deadline), but `.max(0.0)` and the cast erase every negative result; `-0` also reads 0. Positive just-below-half needs a sub-ms remainder from integer-ms inputs. | `golden/draft_board.json` via `tests/draft_board.rs:1229` |
| `draft_board/session.rs:1898` advisor fill `score/max*100` | `max` folds from `0.001` with `f64::max` (:1847) so it is positive; a negative `score` would give a negative percent. In the golden file all 17 recorded scores are `>= 0` (verified by parsing `golden/draft_board.json`), so the ratio is `>= 0` there. | `golden/draft_board.json` |
| `overlay/jungler.rs:128` `lostAfterSeconds` | `finite()` (:69) is only `is_finite`, so a negative input is possible — but `.clamp(10.0, 300.0)` maps every value below 10 to 10 under both semantics, and above 10 the input is positive. Final result identical for all inputs. | `golden/overlay_jungler.json` via `tests/overlay_b.rs:24` |
| `overlay/jungler.rs:321` | No: `n.max(0.0).ceil()` is a non-negative integer; rounding is the identity. | `golden/overlay_jungler.json` |
| `overlay/jungler.rs:480` `heat_color` | No: `t = clamp01(p)` (:479) and both colour constants are positive (`[255,184,77]`/`[255,59,71]`, :44-45), so interpolation stays in `[59,255]`. | `golden/overlay_jungler.json` |
| `overlay/jungler.rs:607` | No: `n.max(0.0)`. | `golden/overlay_jungler.json` |
| `overlay/loadscreen.rs:75` (`to_fixed_1` tie path), `:228`, `:237` | No: the only caller passes `(k+a)/d` with all fields through `finite()` (:58, requires `>= 0`) and `d > 0`; `:228` rate is filtered to `[0,1]` × games `> 0`; `:237` wins filtered to `0 <= wins <= games`, games `> 0`. All inputs `>= 0`. | `golden/overlay_loadscreen.json` via `tests/loadscreen.rs:155` |
| `overlay/next_buy.rs:232` `fraction*100 as u8` | No: `fraction` is `1.0` or `(gold/cost).clamp(0.0,1.0)` (:212-218), so the product is in `[0,100]`. | `golden/overlay_next_buy.json` |
| `overlay/panels.rs:122-123` anchors `view*fx` | Anchors are fractions in `[0,1]` (`PANEL_ANCHOR` in `companion-overlay/src/layout.rs`, `anchor_of`); and any negative product is erased by `clamp_panel_pos`'s `js_max(0.0, …)`. Final `PanelPos` identical for all inputs. | `golden/overlay_panels.json` via `tests/overlay_b.rs:42`, plus `panel_placement_prefers_saved_then_anchor_then_stack` (`tests/overlay_b.rs`) |
| `overlay/timeline.rs:193,352-354,362,383` | No negative input reaches a visible difference: `Geometry::of` floors are applied with `.max(180/20/3)`; `height` used at :193 is already floored; `axis_y` clamps the fraction to `[0, HORIZON_S]` (:361) so `height*(1-f)` is `>= 0`; `row_height/2 >= 10`. Golden view heights are positive. | `golden/overlay_timeline.json` |
| `trends/layout.rs:96,123,168-194,228` | Negative tick-side inputs exist (`nice_min`, ticks, :175-194), but B already rounds halves toward +∞; canonical differs from B only in the sign of a zero result. Tick labels pass through `number_text` (:137-140) which maps `±0` to `0.0` before `js_number_string`, tick equality is numeric (`-0.0 == 0.0`), and `decimal_places` only compares numbers. `nice_num`/`num_spaces`/`auto_skip` inputs are `>= 0` by construction (:154 guard, spacing `> 0`, `count`/`limit` positive). | `golden/trends.json`, `golden/trends_view.json`, unit tests in `layout.rs` (`nice_numbers_are_one_two_or_five_times_a_power_of_ten` kept, now exercising the canonical function through the import) |
| `overlay/augments.rs:36` `round2` callers (:101-113 metrics, :242 max_width, :252, :255, :265 top, :266 left) | Metrics are a positive chain: `resolution_scale` clamped to `[0.4,1]` (:95), `origin[2] > 0` guarded (:219), rect sides positive (:47), fonts floored at `MIN_TEXT_CSS`. `max_width` (:242) can be negative for a tiny viewport, but any negative result is `< metrics.min_width` (positive) and returns `None` under both semantics. `top` (:265) is `>= 8` by the `highest_top`/`lowest_top` guard (:262-265); `left` (:266) is bounded below by `first >= 8` up to the `<0.005` rounding of `max_width`. No negative half is reachable in the golden inputs. | `golden/overlay_augments.json` via `tests/overlay_b.rs:33`, `golden/overlay_augment_badges.json`, `golden/overlay_augment_selection.json` |
| `overlay/item_diff/view.rs:249` `whole` | Callers pass non-negative values (`known_value` sums, player values; `delta_view` calls `whole(-delta)` only in the `delta < 0` branch, :287). `whole` is also `pub` and directly unit-tested with negatives (`-2.5 -> "-2"`); the `rounded == 0.0` guard (:250) normalises `-0` to `"0"`, so B→canonical/A→canonical signed-zero is invisible. | `golden/overlay_item_diff_view.json`, `whole_numbers_round_like_math_round` (`tests/overlay_item_diff_view.rs:206`) kept unchanged in behaviour |
| `overlay/minimap_tool.rs:213` `rounded_text` | Draft-rect fields and a typed duration can be negative (existing unit test pins `-0.4 -> "0"`, `-0.5 -> "0"`, `-1.5 -> "-1"`). B already rounds negative halves toward +∞; canonical differs only by `-0` sign, normalised by the `rounded == 0.0` guard (:214). Output identical for every input. | `golden/overlay_minimap.json`, `a_rounded_field_reads_like_string_of_math_round` (`minimap_tool.rs:697`) |
| `pet.rs:634` sprite `Math.round(dx/2)` | `dx` comes only from the enumerated stride tables (`[-2,1,0]`, `[0,-1,2]`, `pet.rs:620-622`), so `dx/2 ∈ {-1,-0.5,0,0.5,1}` and the `as i32` cast erases `-0`. | `golden/pet.json` via `tests/pet.rs:11` |
| `shell.rs:223` `autoscale_zoom` | `capped*100` can be negative only for a negative window width; the result is then `<= 0` and `.max(1.0)` returns 1 under both semantics. A visible result `> 1` requires `capped > 1`, i.e. a positive product, where C and canonical agree. Final result identical for all inputs. | `autoscale_zoom_golden_cases` (`crates/companion-core/tests/shell.rs:97`, positive window sizes) |
| `companion-overlay/src/layout.rs:44` stack `x = view_w * 0.62` | Viewport width is positive in every caller/test (`tests/layout.rs`). No negative input in tests; a negative width would now follow JS. | `crates/companion-overlay/tests/layout.rs` |
| `companion-overlay/tests/panel_augment_badges.rs` test copy | Callers are `viewport*dpr` (positive), `220.0*dpr` (positive, negation outside), and its `round2` over the positive augment metrics above. For `x >= 0`, canonical equals the old production `f64::round`, so the frozen snapshots (produced by production code) cannot shift. | `crates/companion-overlay/tests/panel_augment_badges.rs` snapshot tests (files untouched) |

## Done

- Added the one canonical `pub fn js_round(x: f64) -> f64` in
  `crates/companion-core/src/js_value.rs:173` (post-change): floor-based tie rule on the
  exact value (no `(x+0.5)` floating addition), NaN/±Infinity pass through, and a result
  of zero from a negative input is `-0.0`, matching JS `Math.round`.
- Added `pub use js_value::js_round;` in `crates/companion-core/src/lib.rs:22` so
  `companion-overlay` (and its tests) can call `companion_core::js_round`; the other
  `js_value` helpers stay `pub(crate)`.
- Deleted every private copy and imported the canonical function instead:
  `draft_board/session.rs`, `overlay/jungler.rs`, `overlay/loadscreen.rs`,
  `overlay/next_buy.rs`, `overlay/panels.rs`, `overlay/timeline.rs`, `trends/layout.rs`,
  `companion-overlay/src/layout.rs`, and the test-local copy in
  `companion-overlay/tests/panel_augment_badges.rs` (replaced by
  `use companion_core::js_round;`; its `round2` helper is unchanged).
- Switched the inline/`f64::round` Math.round ports to the canonical function:
  `overlay/augments.rs` `round2`, `overlay/item_diff/view.rs` `whole`,
  `overlay/minimap_tool.rs` `rounded_text`, `pet.rs` sprite midpoint,
  `shell.rs` `autoscale_zoom`.
- Behaviour change is exactly the decided one: negative halves now round toward +∞
  (`-2.5 -> -2` instead of `-3` at the former C sites), signed zero follows JS, and the
  largest double below a half no longer rounds up. Per the table above, every switched
  site either cannot receive a negative half, erases it (clamp/cast/`max`), or normalises
  `-0`, so no golden or snapshot input can change value. Callers keep their own casts.

## Deleted tests

None. No test was deleted or weakened. The existing test that called a private copy
directly, `nice_numbers_are_one_two_or_five_times_a_power_of_ten` (`trends/layout.rs`,
asserts `js_round(-2.5) == -2.0` and `js_round(2.5) == 3.0`), now exercises the canonical
function through the import with its assertions verbatim;
`a_rounded_field_reads_like_string_of_math_round` (`overlay/minimap_tool.rs`) and
`whole_numbers_round_like_math_round` (`tests/overlay_item_diff_view.rs`) are untouched.

(The deleted *code* is the eight private `fn js_round` bodies in `src`, the five
inline/`f64::round` port expressions listed under Analysis, and the test-local helper
definition in `panel_augment_badges.rs` — that helper was a definition, not a test, and
every test case in that file still runs, now against `companion_core::js_round`.)

## New or changed tests

- New: `js_round_table` in `crates/companion-core/src/js_value.rs:393` (post-change).
  Covers `2.5, -2.5, 0.5, -0.5, -0.4, 0.4, 0.49999999999999994, -1.5, 1e20, -0.0,
  +Infinity, -Infinity` with sign-of-zero assertions, plus `NaN` via `is_nan`.
- Changed (assertions unchanged, resolution changed): the `js_round(-2.5)`/`js_round(2.5)`
  assertions inside `nice_numbers_are_one_two_or_five_times_a_power_of_ten`
  (`trends/layout.rs`) now resolve to the canonical function via the module import
  (`use super::*` in its test module). No assertion text was edited.
- Unchanged but now covering the canonical function through their subjects:
  `a_rounded_field_reads_like_string_of_math_round`, `whole_numbers_round_like_math_round`,
  `autoscale_zoom_golden_cases`, and all golden-file tests listed in the Analysis table.

## Needs the orchestrator

- Run the gates (not run here, per ticket): `scripts/gates.sh rust` (fmt check, clippy
  `-D warnings`, tests of both workspaces) and `npm run verify`. In particular confirm
  the golden files listed in Analysis still pass byte-for-byte, `cargo fmt` accepts the
  import placement, notably the `pub use` in `lib.rs` next to the `pub(crate) mod` line),
  and that the `trends/layout.rs` test module's
  `use super::*` brings the imported `js_round` into scope as expected.
- Confirm the two borderline untouched `.round()` sites are intended to stay out of scope:
  `trends/chart.rs:205` (`coord`) and `pet.rs:392` (`nearest_walkable` steps). Neither
  comment claims a `Math.round` port; for `pet.rs:392` the argument is a positive radius,
  so switching would be behaviour-identical anyway. If the orchestrator wants literal
  one-function purity, switching both is a two-line follow-up inside this ticket's files.
- Decide whether the `shell.rs` inclusion (justified above by the literal JS in
  `theme.rs:143`) is wanted; it is provably output-identical for all inputs, so keeping
  or reverting it changes no behaviour.

## Risks

- Signed zero at formatting sites that do not normalise it: `draft_board/session.rs`
  advisor fill formats `js_number_string(js_round(...))`, and Rust prints `-0` where JS
  prints `0` (pre-existing `js_number_string` port limit, noted in `js_value.rs`). A
  hypothetical suggestion with a tiny negative score would now read `-0%` instead of
  `0%`. No golden case has a negative score (verified above), and this is the JS
  `Math.round` sign the ticket explicitly asked to keep.
- The just-below-a-half fix (`0.49999999999999994 -> 0`) changes results only for inputs
  that are exactly the largest double below a half (or the analogous ties at other
  magnitudes). Golden inputs were checked site-by-site above; none can produce it
  observably, and where it could occur the canonical function matches the recorded JS
  oracle better than the old A copies did.
- `trends` tick values can now be `-0.0` instead of `0.0` internally. Labels normalise
  zero (`number_text`), comparisons are numeric, and Rust `==` treats `-0.0 == 0.0`, so
  golden comparisons are unaffected; anything serialising a tick with `{:?}`/JSON in
  future would print `-0.0` — no such site exists today.
- `lib.rs` gains one public re-export (`companion_core::js_round`). It is the minimal
  surface needed for the overlay crate; if the orchestrator prefers
  `companion_core::js_value::js_round`, making `js_value` a `pub mod` is a one-line
  alternative with a larger public module.
