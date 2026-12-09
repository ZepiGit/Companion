# Review PW-2 — working-tree diff (Skills/Wards fixes)

Reviewer: ReviewPW2 (read-only; no cargo/npm run, no app launch). Scope: `git diff` of 11 files
(5 src, 5 tests, 1 PNG). Gate results quoted from the implementer report, not re-run.

## Verdict: APPROVED (no blockers, no majors; minors below are optional follow-ups)

## Per fix

### 1. Next skill: walk over the stored order (`crates/companion-core/src/overlay/skills.rs:160-175`)
- Correct. With ranks taken per key and a running count per key, the next skill is the first entry whose
  count exceeds the live rank. For a player who follows the order, at level L the ranks are exactly the
  counts of `order[0..L]`, so the walk stops at `order[L]`. That is the old `order[spent]`, for every
  level 1..18 (`panel_skills.rs:244` pins all 18 plus the final `Maxed`).
- Free/auto R ranks (Jayce/Elise/Nidalee/Karma): extra R ranks only satisfy R entries early and never
  consume basic-skill entries. When a provider order has no R entries, R is ignored entirely. Hand-traced
  red: `Q1 R1..3` gave E/Q/Q under the old sum, and now gives W (`panel_skills.rs:211`).
- Deviations: the earliest missing entry is named. I re-derived the 7 golden cases that changed
  (`overlay_skills.rs:92-99`) against Ahri's order, and each is correct. Some are real improvements:
  `one-point-left` used to say "Next: W" while W was already at its cap, and now says R.
  `w-and-e-maxed` used to point at E, which was capped, and now points at Q.
- Maxed/hidden: `Maxed` now means "every entry satisfied", which is the same as before for orders that
  are followed. A non-skill entry is now hiding as soon as the walk *reaches* it (previously only when
  `spent` landed on it). As a result, `gap-trailing-empties-after-the-last-point` is hidden instead of
  `Maxed`, and the test that used to edit `order[6]` now edits `order[3]`. This matches the module rule
  "an entry that is no skill hides the panel", and it is declared as a deviation. Accepted.
- Snapshot `skills_ingame-gold-short.png` is intended. The fixture has Q5 W4 E4 R3 at level 16. Ahri's
  order wants E5 before W4, so the next skill is E. The image shows "Next: E" with W no longer lit.
- No allocation added: `[f64;4]`/`[i32;4]` arrays. `key.to_string()` per key existed before.

### 2. Case-insensitive slug (`crates/companion-core/src/overlay/item_diff/view.rs:440-453`)
- One shared helper. The URL now uses the table's spelling (`Fiddlesticks.png`), not the live key. This
  is the right choice, because Data Dragon paths are case-sensitive.
- Consumers: `portrait_url` has two callers, `item_diff/view.rs:326` (item-diff player rows) and
  `wards.rs:318`. The item-diff change ("aatrox" now gets a portrait) is the same defect class and is
  wanted. Both golden overrides are explicit (`overlay_item_diff_view.rs:245-251`,
  `overlay_wards_panel.rs:210-216`).
- The Skills lookup already used `context::normalize` (lowercases), so it needed no change. The
  FiddleSticks skills test (`panel_skills.rs:189`) is a guard only and was not red before. The report
  calls it a guard, so this is not a finding.

### 3. Ward panel only on verified Rift (`crates/companion-core/src/overlay/wards.rs:302-304`)
- Reuses `context::normalize_context(..).mode == "RIFT"`, so there is no second rule. The live payload
  carries `queueId`/`mapId`/`gameMode` (`companion-backend/src/live_client.rs:287-288`).
- The cases are covered in `panel_wards.rs:258`: ranked Rift is shown, Practice Tool on map 11 with no
  queue is shown, and ARAM 450, Mayhem 2400, Arena and `{}` are hidden.
- Cost: models are cached by store revision (`companion-overlay/src/app.rs:1238-1247`), so the String
  allocations in `normalize_context` do not happen per frame.
- Preview scenarios: every non-Rift scenario snapshot I opened (`scenario_overlay-w2-inhib-aram_*`)
  has no ward panel, so the scenarios need no update. `[INFERENCE]` `tests/scenarios.rs` was not run
  by the implementer, and I did not check the Mayhem and Arena scenario PNGs image by image.

### 4. Champion-table retry (`crates/companion-overlay/src/catalog.rs:511-531`, `:827-832`, `:987-1000`)
- Admission requires three things: champions are missing, no manifest call is pending, and
  `MetaChain::ask(key) == Begin`. The `ask` check reuses the existing failure lock
  (`lock_end = now + max(60 s, Retry-After)`), measured from completion. The key is the one `ask_meta`
  builds (`MetaKey::new(manifest.version, locale)`).
- Single flight: a running chain answers `Join`, so the tick does not admit it. Covered at
  `panel_skills.rs:286-289`.
- Stop on success: once champions are installed, the tick is never admitted (`:303-307`).
- Locale reset: a new locale is a new key, so the old key's failure does not block it (`:338-341`).
- Live only: `on_live(false)` returns `None`. The caller passes `in_game` (`cli.rs:989`).
- No lock is held across `.await`. `retry`, `claim_champions` and `finish` are synchronous, and the
  claim guard is consumed before `eprintln!`.
- Backoff judgement: **adequate.**
  - First retry in a live game. Failures usually happen at the connect/locale request (`cli.rs:873`),
    which comes before or at the loading screen. Loading takes 30–90 s, so the 60 s lock has normally
    expired by the first in-game tick, and the retry fires on that tick.
  - Worst case is a failure during the game itself: about 60 s without the Skills panel, against 5 s
    under the ticket's schedule.
  - Reusing the chain keeps one state machine and keeps JS parity (`_metaFailedUntil`), and it honours
    the server's Retry-After. A 5/15 s pre-schedule would need a second scheduler or a change to
    `FAILURE_LOCK_MS`, which the main app shares. Not worth it.
- Logging goes to stderr with the `overlay: …` prefix, as decided by the orchestrator, not `tracing`.
  One record is written per failed, claimed attempt. Before this change, `get_static_meta failed` was
  only logged inside an `Installed` result. The new path covers the same cases, plus a champion failure
  next to an item failure, which was previously silent.

### Tests really red without the fix (hand-traced, not executed)
- Red before the fix: `free_ultimate_ranks…`, `a_deviation…eighteen_points`,
  `fiddle_sticks_uses_the_canonical…` (exact match failed), `ward_panel_is_visible_only…` (ARAM was
  shown), and `missing_champions_retry_on_live…` (old `retry` returned `None` with no item tick due).
- Guards that were green before: `following_the_order…`, `skills_resolve_fiddle_sticks…`.

## Findings

All are **minor**; none blocks.

1. **minor — log record shape:** `crates/companion-overlay/src/catalog.rs:831` writes `error={error}`
   unquoted.
   - Runtime effect: host error text can contain spaces or newlines. That breaks the one-line
     `key=value` record that the existing free-text field quotes as JSON (`cli.rs:99-104`,
     `renderer_fallback_record`).
   - Fix: `error={}` with `serde_json::Value::String(error.to_owned())`, and update the unit test at
     `:839`.
2. **minor — misleading fields:** `catalog.rs:827-832`.
   - `attempt=` prints the meta chain number. That counter is shared by waiting attempts and loads, so
     it is not a failure count.
   - `next_retry_s` duplicates `lock_end` (`meta_chain.rs:592`) and claims a time. In practice the
     retry fires only on the next in-game tick or locale event after that time.
   - Fix: rename to `chain=` and `retry_after_s=` (or "earliest_retry_s"), or derive the value from the
     chain's stored deadline. `retry_after_ms` is also parsed twice, at `:987-991` and inside `finish`
     at `:313`, which is a nit.
3. **minor — stale docs:**
   - `crates/companion-core/src/overlay/skills.rs:98`: the `Line::Maxed` doc still reads "Every point
     of the saved order is spent". It should be "every entry of the saved order is met by the live
     ranks".
   - `crates/companion-overlay/tests/panel_skills.rs:346-348`: the test name and comment still describe
     "entry after the points spent". They should be renamed or reworded to "earliest unmet entry".
   - Nit: the module doc reflow at `skills.rs:12-14` left a short broken line.
4. **minor — golden handling:** the item-diff and ward goldens are patched by `if case.id == …` inside
   the filter (`overlay_item_diff_view.rs:245`, `overlay_wards_panel.rs:210`), instead of through a
   deviation table.
   - Runtime effect: none. The cost is that the "deviation really differs" guard that
     `overlay_skills.rs:143-152` has does not cover these two overrides.
   - Fix: optional; move both overrides into a `deviation()`-style table.
5. **observation `[INFERENCE]` — custom games:** the LCU reports `queue.id` (likely −1 or 0 for
   custom lobbies) when the game id matches (`lcu_client.rs:94`).
   - Runtime effect: `mode()` maps any unknown queue id to `UNKNOWN` (`context.rs` `mode`). The ward
     panel is therefore now hidden in Rift custom games, like the item overlay and runes already are.
   - This follows the ticket ("unknown → hidden"), but it matters for live checks in the authorized
     Custom Games. Use the Practice Tool (queue-less, map 11) to verify the ward panel live.
6. **observation `[INFERENCE]` — tests not run:** I executed nothing. `tests/scenarios.rs` and the full
   `cargo test -p companion-overlay` were not run by the implementer either, and are not covered by
   the report. Run them once at the join, single-threaded, before commit, together with the CLAUDE.md
   gates. A CHANGELOG entry is still due, at the orchestrator's discretion.
