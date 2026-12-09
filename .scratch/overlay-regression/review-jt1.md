# Review JT-1 — Jungle tracker "Aktiv bis Minute"

Scope: `git diff` of the JT-1 files only (item-diff/scoreboard hunks in `i18n.json` and
`golden/overlay_cards.json` belong to another lane and were ignored). Read-only review; no cargo/npm run.

## Verdict: CHANGES_REQUIRED

The functionality is correct: the game clock comes from the live client, the cut-off releases capture through the
existing "not wanted" path, data is cleared without inventing values, old configs load, and en/de/es/ko are present.
Two majors keep it from merging. The new code will very likely fail the `cargo fmt --check` gate, and the backend's
cut-off wiring has no test that would catch it being removed.

## What was verified (by reading the code)

- **Game-time source (D-04):** `tracker_active(live.game_time, …)` (`crates/companion-backend/src/jungle_tracker.rs:179`)
  uses `Live.game_time`. That value is refreshed from `gameData.gameTime` on every 1 s live poll
  (`jungle_tracker.rs:705-717`, also on polls where `changed == false`). No value is invented. The cut-off is
  `< minute*60`, so 15 → stops at 900.0 s (boundary test `:1921`).
- **Capture released:** `current()` (`:1513`) and `current_without_lock()` (`:1913`) both gate on `tracker_active`.
  At the limit the loop takes the `else` branch (`:1584ff`), which calls `lifecycle.step(…, false, …)` and
  `stop_capture` (drops the `View`), resets `device`/`winrt`, and clears detector, assets, estimator, observations and
  probability. The emit path also re-checks `current_without_lock` under the lock (`:1830`), so a late frame cannot
  overwrite `time_limit` with `tracking`. Only the polling observer thread stays alive, as it does between games today.
  [INFERENCE] Dropping `View` closes the WGC session, as on every other stop reason.
- **Log once:** the `else` branch calls `capture_status`, which logs `Jungle-Aufnahmeentscheidung status="time_limit"`
  once (deduped by `logged_status`).
- **Data cleared:** `set_status(…, "time_limit", None, true)` (`:1581`) nulls probability, sighting and jungler.
  `validate_snapshot` drops the carried fields for `time_limit` (`jungler.rs:274`). The page hides card, heat and
  canvas (`jungler_page.rs:751`, test `overlay_jungler_page.rs` new case).
- **Lowering below the current time:** `set_jungle_tracker_config` stores the config (`:423`). The next 200 ms tick
  publishes `time_limit` and drops capture.
- **Raising the limit:** `generation` was set to `None` in the `else` branch, so the next current tick reloads assets
  (`loading_icons` → `tracking`). The lifecycle restarts at once (backend test asserts `Start`).
- **Next game / restart:** a new session key, or `old.game_time > live.game_time`, marks the live data `changed`
  → `clear("loading_icons")` with the new `game_time` → active again. Between games, live data older than
  `LIVE_TTL` → `waiting_game`.
- **Pause:** the clock freezes below the limit, so nothing changes; existing `CLOCK_TTL` handling applies.
- **Backward compatibility:** the backend `Config` field is `#[serde(default, skip_serializing_if)]`, so stored JSON
  without it loads as `None`. `normalize_config`/`build_config` treat absent or `null` as the whole game and reject
  4, 61, 5.5, `"15"` and `true`. Sending `null` removes the field (chain test).
- **i18n:** `jungle.activeUntil`, `jungle.wholeGame` and `jungle.status.time_limit` exist in en/de/es/ko. The SSR test
  checks all four languages and the live card text.
- **Manifest:** the `jungle-settings` count goes from 8 to 9 and includes `#jungle-active-until`. The control is
  disabled under `switches_disabled`, the same as heatmap and callouts. The SSR test shows it stays enabled in
  `time_limit`, so the user can raise the limit.

## Findings

### Blocker
None.

### Major

1. **The new code is not rustfmt-formatted; the CI `cargo fmt --all -- --check` gate will very likely fail.**
   [INFERENCE: high confidence, because the repo has no `rustfmt.toml` and these are default-style violations.
   Not run, because this review is read-only.]
   - `crates/companion-app/src/live/jungle_card.rs:128`: `name: None, chip: None,` puts two fields on one line.
   - `crates/companion-app/src/settings/overlay/calibration.rs:270-272` (`bound.then(|| read_overlay(… {` chain) and
     `:285`: a one-line `let … else { return };`.
   - `crates/companion-backend/src/jungle_tracker.rs:1921-1950`: `assert_eq!(lifecycle.step(…), …)` and
     `assert!(serde_json::from_value…)` lines run past 100 characters.
   - `crates/companion-app/tests/overlay_ssr.rs` (new tests) and `crates/companion-core/tests/overlay_cards.rs:1541ff`
     have long single-line asserts and `match lang { … }` written inline.

   Fix: run `cargo fmt --all` in both workspaces (root, and `crates/companion-app`), then `--check`.

2. **The backend cut-off wiring is untested.** The new backend test (`jungle_tracker.rs:1921`) only feeds the pure
   function's bool into `CaptureLifecycle::step`. Deleting `&& tracker_active(…)` from `current()` (`:1513`) or
   `current_without_lock()` (`:1913`), or the `set_status(…"time_limit"…)` block (`:1579-1583`), would leave every
   test green. Fix: extend `a_live_reply_one_poll_period_late_keeps_the_observer_bound` (`:2523`) or add a
   sibling test:
   - `live()` has `game_time: 200.0`.
   - With `inner.snapshot.config.active_until_minute = Some(5)` and `game_time = 300.0`, assert
     `!current_without_lock(&inner)`.
   - With `Some(6)`, assert it is true.
   - With `None` and `game_time = 7200.0`, assert it is true.

   If a `Handle` test harness is available (the test at `:2516` reads `published`), also assert that the published
   status is `time_limit` and that `jungler`/`probability`/`sighting` are null.

### Minor

3. **Status flicker after the limit.** Any `changed` ingest after the cut-off runs `clear("loading_icons")`
   (`jungle_tracker.rs:707-709`), and a pause longer than 15 s runs `clear("unavailable", …)` (`:640`). Either one
   publishes a non-`time_limit` status for up to one tick (~200 ms), or for the whole pause. Changed live data
   includes a moved game window, a minimap change or a roster change. During that time the overlay may briefly
   show the `loading_icons` state and the live card hides. Fix: inside the ingest, check `tracker_active` and
   publish `time_limit` directly instead of `loading_icons`. Or accept it as cosmetic.
4. **Calibration detection still captures after the limit.** `detect_jungle_tracker_calibration` (`:472`) /
   `calibration_current` ignore `active_until_minute`. It runs only when the user clicks, but the ticket says
   "no screen capture" after the limit. Either gate it, or state the exception in the hint.
5. **Downgrade compatibility.** The backend `Config` keeps `deny_unknown_fields` (`:147`). An older build from the
   `%OUT%\build-NN` archive reading a config saved with `activeUntilMinute` fails `load_config`, so the tracker will
   not initialise. Forward-only is acceptable under the repo rules, but say so in `CHANGELOG.md`, or drop
   `deny_unknown_fields`, which is a separate decision.
6. **Duplicated constants.** The minute list `[5,8,10,12,14,15,20,25,30]` appears in
   `settings/overlay/calibration.rs:273` and `overlay_cards/model.rs:579`. The range `5..=60` appears in
   `jungler.rs:117`, `jungler.rs:146` and backend `:172`. The card-text parity (`model.texts`) ignores the extra
   option that SSR adds for a stored value outside the list (e.g. 60). Fix: one `pub const ACTIVE_UNTIL_OPTIONS` /
   `ACTIVE_UNTIL_RANGE` in `companion-core::overlay::jungler`, used by both (the backend keeps its own copy because
   the crates are independent).
7. **Preview coverage.** The manifest marks `#jungle-active-until` as `automated`, but no Playwright spec touches it.
   `tools/preview/mock-bootstrap.js:278` `validJungleConfig` does not validate `activeUntilMinute`, and the fixtures
   have no `time_limit` variant, so the live-card text cannot be seen in the preview. Fix: add one step to
   `tests/preview/next/overlay.spec.js` near `:313` (select 15 → the sent config carries 15; "Whole game" → the field
   is gone). Add a range check to the mock. Optionally add a `time_limit` jungle variant.
8. **Stale doc comment.** `jungler.rs:243` still says "After `disabled` or `waiting_game` nothing" and should also
   name `time_limit`.
9. **Wording.** `jungle.status.time_limit` says "Tracker paused" / "pausiert", which reads like a game pause.
   Wording such as "Tracker stopped: minute limit reached" / "beendet" is clearer. No `…Body` key exists for it; that
   is harmless today because `build_body` is never reached for `time_limit` (`jungler_page.rs:751`).
