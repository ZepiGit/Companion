**Verdict: APPROVED.** All 11 items are resolved. I found no blocker or major problem, only three minor points. I read the code and diffs only; I ran no builds or tests.

## Per item

**1. RESOLVED.** `crates/companion-overlay/src/cli.rs:555-569`: the second lock and `write_failed` are gone. On a failed push the shell now only logs `"storage write chain ended; dropping the {} write"`, under a comment saying every caller already holds the store lock. I checked that claim: `app.rs:529-547` takes `shared.lock()` before calling `shell.save_panel_pos`, and `apply_event` (`app.rs:900-914`) says it must run under that lock. The push can only fail once the drain task has stopped, because `WriteChain` keeps its own sender alive (`writes.rs:57-61`).

**2. RESOLVED.**
- `item_diff_scoreboard.rs:306` takes `background: &str` again.
- `app.rs:1278-1281` reads `.get("overlayBackground_v1").unwrap_or("none")`.
- `git diff df0f4d3 84a7e2e` shows no difference in the `paint` branches (`:360-443`: `let full = background == "full"`, the subtle/full fills, the full strokes, `!full` for the outline) or in the `app.rs` read.
- For `"none"` the painted result is unchanged from `c4133e2`. The player-value colour is now `GOLD` (`C8AA6E`, line 340); before the fix it was `self.theme.gold`, which is `css_color("#c8aa6e")` (`theme.rs:349`), and `self.theme` is only ever `Theme::overlay()` (`app.rs:224`). No polygon is drawn and the outline stays `true`.
- `tests/panel_item_diff.rs:290` passes `"none"`, as in `df0f4d3`.

**3. RESOLVED.** `tests/callouts.rs:339` and `:354` both read `assert!(shell.state.jungler().node().content.is_some(), "card");` and come before `assert_eq!(note_of(&shell.state), None)`. That matches the old `.expect("card")` check.

**4. RESOLVED.**
- `normalize.rs:177` is again `"population": value["metadata"]["population"].as_str().unwrap_or(if queue == "SR" { "ranked-solo" } else { queue })`, the same as `df0f4d3` line 174.
- `source_context_keeps_a_numeric_population` is deleted.
- The new test `a_numeric_population_still_matches_the_population_type_of_other_providers` (`:667-692`) compares lolalytics with `population: 12345` against mobalytics with no population. Both default to region GLOBAL with the same tier and patch. It asserts `json!("ranked-solo")` and `same_population(&base, &donor)`. With the numeric version, population would be `"12345"`, so both assertions would fail.

**5. RESOLVED.** `lolalytics_direct.rs:49-51` lists `"path", "cid", "champion", "page", "mode", "lane", "tier", "region", "patch", "status"`, identical to `df0f4d3`.

**6. RESOLVED.** In `tests/catalog_args.rs`:
- Two wrong flags: `:63` `{ "withStatus": 1, "allowFallback": "no" }` must name `withStatus`, `integer \`1\``.
- Map value: `:69` `{ "withStatus": {} }` must report `"map"`.
- Null and omitted flags (`:96-110`): `command_args::bind` on `{}` must show `with_status: None` and `allow_fallback: None`. `json!(null)`, `{withStatus:null}` and `{allowFallback:null}` must produce the same `Debug` output.

These run offline: binding happens before any catalog load, and `bind` is public (`command_args.rs:35`, `lib.rs:31`). Some `df0f4d3` cases are not pinned again: `false`/`true`/`locale` values, and `withStatus:true` + wrong `allowFallback`. The item did not ask for them.

**7. RESOLVED.**
- `session.rs:1145-1153` and `:1274-1280` (the synergies lookup) use `.champs.as_ref()...get(&champion)` / `env.assets.champs.as_ref()?.get(&id)` again, matching `df0f4d3` lines 1174 and 1303.
- Display lookups keep `champ_by_id`: `session.rs:332` and `banner.rs:80`.
- The doc comment at `banner.rs:76-77` now reads "resolved through `Assets::champ_by_id` (a 60000+ display id answers for its base champion)".

**8. RESOLVED.** `minimap_layer.rs:77-80`: `let (x, y) = (number(value.get("x"))?, number(value.get("y"))?);`. This is byte-identical to `df0f4d3` lines 82-85, so an array `[x, y]` is rejected again.

**9. RESOLVED.**
- `role_label` at `banner.rs:86-99` matches `df0f4d3`, including `"MID" => Some("pos.mid")`.
- `versus_label` (`:104-109`) maps only `"MIDDLE"` and is used only for the versus line (`:210`). The chip still uses `role_label` (`:121`).
- `the_versus_line_translates_every_lane_spelling` (`:447`) goes through `live_snapshot` and `banner_matchup` and checks `· Sup/ADC/Sup/Mid vs Ahri` for UTILITY, BOTTOM, SUPPORT and MIDDLE. `live_matchup::resolve` keeps the raw role, so each spelling really reaches `versus_label`.
- `the_chip_keeps_the_raw_spelling_of_middle` (`:485`) asserts `Some("MIDDLE")`.

**10. RESOLVED.**
- `appearance.rs:18-27` `card_texts` is a single motion-card entry. The diff against `df0f4d3` shows no change to `card_texts`, and `settings_ssr.rs` uses `rendered.len()` again with no pet-card block.
- The spec expects `"1 of 1 cards match"` (`settings.spec.js:88-89`).
- Still present: the escaped `settings_json` with `serde_json::to_string` plus its test `settings_json_escapes_quotes_in_the_string_fields`, and the single-pass `dom_lines::decode` plus `text_of_decodes_entities_in_a_single_pass`.

**11. RESOLVED.**
- `overlay-cards.css`: the `.preview-muted {…}` rule is gone, as in `df0f4d3` (only `-fill` and `-text` remain, at lines 156 and 162).
- `style.css:2115` uses `var(--bg3)`, `:3415` uses `var(--bg-card)`, and `:3628` has `.state-chip--ok {` alone. These match `df0f4d3` (lines 2150, 3484 block, 3704).
- `rg profileView tests/preview` finds nothing. The only spec changes are one comment line in `next/profile.spec.js:11` and the deleted assignment in `profile-repair.spec.js`. No test, title or assertion changed.

**Out of scope and snapshots**
- One change is not needed for any item: the doc comment in `crates/companion-ipc/src/payloads.rs:83-84`. It is correct, since `publish_change` exists at `storage.rs:242` and `StorageChange` no longer exists. It is documentation only. Everything else in the commit belongs to an item.
- `tests/panel_item_diff.rs` changed only to match the restored signature.
- No golden, snapshot or png file is touched (`grep -iE 'png|golden|snapshots'` finds nothing).

## New problems
- **MINOR** `crates/companion-overlay/src/writes.rs:54-56`: the `push` doc comment still says "the write comes back in the error so the caller settles its ticket (rollback) instead of losing it". The only caller (`cli.rs:559-568`) now drops the write and logs it, so the comment contradicts the code.
- **MINOR** `crates/companion-core/src/draft_board/session.rs:1145-1153, 1274-1280`: no test pins that a 60000+ id sends no recommendation or synergies request. The `champ_by_id` regression already slipped in once unnoticed. Item 7 did not ask for a test.
- **MINOR** (project rule 8, not specific to this commit): `CHANGELOG.md` is unchanged across all of `df0f4d3..84a7e2e`.

No test covers the `"subtle"`/`"full"` paint branches; `df0f4d3` did not have one either, so this is no regression.

## Not verified
- The pixel output of the overlay and of the CSS reverts against the frozen screenshots; the Playwright run was still in progress.
- That the new tests actually fail when the old code is put back. I checked this by reading the logic only.
- Clippy and test results: I am relying on the orchestrator's report.

## Verdict
APPROVED. Recommended but not required: fix the stale doc comment at `writes.rs:54-56`.