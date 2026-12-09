# Final review — uncommitted tree since HEAD (scoreboard geometry, item diff in Tab scoreboard, PF-1 window cache, jungle "active until", key-only item-diff hold)

Read-only review. Nothing was compiled, run or formatted. Assumed load: one player, one League client, key-poll thread at
in-game rate, live poll at 1 Hz (4 Hz during load-in, every 1–5 s outside games).

## Verdict: CHANGES_REQUIRED

No blocker in the product code. Two majors stop the merge gate: one Playwright test was edited on the wrong row and
now fails, and the overlay snapshots were regenerated on Windows although the Linux pictures are the reference.

## What this change does

The backend learns where League's Tab scoreboard sits. It captures one game frame (via WGC, Windows' window-capture
API) while the item-diff key is held, and stores the result after two presses agree, keyed by client size × HUD
scale × patch. The overlay then draws item values, pair differences and team totals inside that scoreboard, but only
while the key is held. The free item-diff panel is gone. Separately, the overlay window code skips Win32 calls when the
real window already matches. The jungle tracker can stop at a chosen game minute.

## Earlier findings, re-checked

| Finding | Status | Evidence |
|---|---|---|
| perf B1 probe warm-up | Fixed | `scoreboard_probe.rs:297-310` polls `latest()` every 20 ms for up to 1 s and re-checks `valid()` on each pass |
| perf M2 stale geometry | Fixed | `publish` always emits; `on_game_end` resets and publishes (`:97-107`); overlay drops a mismatched HUD scale (`store.rs` `scoreboard_geometry`) |
| perf M3 event origin | Fixed | `item_diff_scoreboard.rs:54-59` uses the live origin |
| perf M4 unconfirmed cache | Fixed | `learn`/`agrees` (`:48-84`); the patch is in the key (`:38-46`) |
| perf M5 PF-1 healing | Fixed | `window.rs` `apply_plan` compares `GetWindowRect`/`IsWindowVisible`; failed calls drop the cache entry |
| perf malgun duplicate | Fixed, but a new dead font load came in (see m4) | |
| perf leftovers (anchor text, illustration) | Fixed | i18n `settings.preview.anchor.itemdiff`, `illustration.rs:359-378` |
| perf fixtures untracked | Still open | `crates/companion-core/tests/fixtures/scoreboard/` (6.6 MB) is `??`; `local_occlusion_regressions` still reads `.scratch` (see m7) |
| perf M6 red-side check | Still open (acceptance item, not a code defect) | `item_diff_scoreboard.rs:115`; CHANGELOG:11 |
| jt1 M2 cut-off wiring untested | Fixed | the new backend test asserts `!current_without_lock`, `!current`, `!calibration_current` at the limit |
| jt1 m3 status flicker | Fixed | `changed` ingest picks `time_limit` and skips the stalled-clock path while over the limit |
| jt1 m4 calibration after the limit | Fixed | `calibration_current` is gated |
| jt1 m6 duplicated constants | Fixed | `ACTIVE_UNTIL_RANGE`/`ACTIVE_UNTIL_OPTIONS`/`active_until_options` in `companion-core::overlay::jungler` |
| jt1 m8 doc comment / m9 wording | Fixed | `jungler.rs` validate_snapshot doc; "Tracker off from minute {minute}." |
| jt1 M1 rustfmt | Not checked (read-only). `jungle_card.rs` was fixed; let the gates decide |
| jt1 m7 preview coverage | Still open | no `activeUntilMinute` in `tools/preview/*` or `tests/preview/next/*`, but the manifest lists `#jungle-active-until` as `automated` |
| jt1 m5 downgrade note | Still open | an older build with `deny_unknown_fields` rejects a config that contains `activeUntilMinute`; CHANGELOG does not say so |

The previous reviewer suspected old-panel leftovers in the texts and the illustration, and a problem with changing the
key. The texts and the illustration are clean. The key path has one real gap (m1). The remaining dead code is the
whole old panel view model (s1).

---

## Blocker

None.

## Major

### M1 — Playwright hold test edited on the wrong row; `npm run verify` goes red
- `tests/preview/next/overlay.spec.js:65,69,73`. `row` is the **timers** row (`#overlay-card-timers-details`). Timers
  still has a mode select (`card.rs` `HoldBlock { panel: "timers", …, key_only: false }`). So `toHaveCount(0)` at :69
  fails. The old step switched timers to "always", which removed `V` from the polled keys. Without that step the
  monitored keys stay `["Tab","V","F5"]`, so :73 (`["Tab","F5"]`) fails as well.
- Runtime effect: none in the product. The binding gate (`npm run verify` → `test:next`) fails.
- Fix: restore the two old lines for timers (`selectOption("always")` and `.hold-key` `toBeDisabled()`). The
  item-diff "no mode select" check already exists in `settings-previews.spec.js:296-300`.

### M2 — Overlay snapshots regenerated on Windows, but the Linux pictures are the reference [INFERENCE: CI not run]
- 44 PNGs under `crates/companion-overlay/tests/snapshots/` changed (scenario_* incl. `ingame-jungler`, `move_mode_filled`).
  CLAUDE.md rule 3 says the Linux baselines are the reference. `crates/companion-overlay/kittest.toml` raises the
  threshold to 2.0 for `[windows]` only, because Windows draws antialiasing pixels up to ~1.5 YIQ away from Linux.
  The `linux-core` CI job compares at kittest's default 0.6 against pictures that are now drawn on Windows.
- Runtime effect: the CI job `linux-core` (`scripts/gates.sh rust`, overlay scenario tests) will probably fail on the
  callout/jungler-card antialiasing pixels.
- Fix: regenerate the changed snapshots on Linux (Mesa/Lavapipe, as CI does, e.g. from the CI artifact). Then run
  twice on Windows at threshold 2.0 to confirm they are stable.

## Minor

### m1 — Changing the item-diff key in game can stay unpolled for users whose stored mode is "always"
- `hold.rs:186` `monitored_keys` → `distinct_hold_keys` (`overlay/panels.rs`) still lists a key only when
  `mode == "hold"`. The settings row for itemdiff is now key-only (`settings/overlay/hold.rs:46-79`), but
  `change_hold` writes back the old stored mode. So an itemdiff entry `{"mode":"always","key":"X"}` keeps `X` out of
  the app's key list. The backend makes up for this with `ensure_scoreboard_key`. That uses `state.scoreboard.key`,
  which `refresh_preferences` updates only on a session change or a key edge of an already monitored key
  (`scoreboard_probe.rs:130,233`).
- Case: the user had stored "always", and in game changes the key from Tab to X. No monitored key is pressed after
  that. Then X is never polled, `down_keys` never contains X, and the item values do not show for the rest of the
  game. Pressing Tab once heals it.
- The same root cause makes `hold_count` (`hold.rs:94`) leave out itemdiff for those users.
- Fix (root, deletes code): for `"itemdiff"`, treat the mode as `"hold"` in `hold_config_for`. Then the app always
  sends the key, and `ensure_scoreboard_key` plus the extra append in `set_monitored_keys` (`hold_keys.rs:109-133`)
  can go [INFERENCE: the app always pushes its key list at boot through `MonitorSync`].

### m2 — `on_game_end` publishes an empty `scoreboard-geometry` on every failed live poll
- `scoreboard_probe.rs:97-107` resets and publishes with no "already cleared" guard. `live_client.rs` calls
  `jungle_on_game_end` on every failed poll (`:57,74,117,151,316,327`). That is every 1–5 s while no game runs, and
  at 4 Hz while the clock is 0 during load-in. The jungle tracker guards exactly this case (`jungle_tracker.rs:619-625`
  comment), and `replay` (`:222-226`) avoids an empty event for the same reason.
- Runtime effect: a steady stream of identical events goes through the bus and the overlay pipe for as long as the
  app runs. In game, one stale reply (`:74/117`) also throws away an unconfirmed first detection and the press state.
- Fix: in `on_game_end`, return without publishing when `session.is_none() && geometry.is_none()`.

### m3 — Two SQLite reads on the key-poll thread for every key edge
- `scoreboard_probe.rs:233` `on_key` calls `refresh_preferences` (reads `overlayHold_v1` and `itemdiff_v1`) before
  anything else, for every monitored key, in or out of game. It runs on the same thread that publishes `global-key`.
  A concurrent storage write (`set_and_publish` holds the storage lock while publishing) delays the Tab edge.
- Fix: refresh both values on `app-storage-changed` for those two keys, or only after the cheap
  `in_game`/session checks pass.

### m4 — Dead font family loads two system fonts at overlay start
- `theme.rs:686-708,752`: `LeagueSansRegular` (arial.ttf + segoeui.ttf, about 1.8 MB read synchronously at start and
  kept in memory) is never used. Only `league_sans()` (bold) draws text. Both `#[cfg(windows)]` blocks also repeat the
  `SystemRoot` lookup that `system_face_paths` already does.
- Fix: delete the regular family and its Hangul hook (about 25 lines). Build the bold list from `system_face_paths`'
  font directory.

### m5 — Feature is silently off without an LCU patch [INFERENCE]
- `cache_key` needs `gamePatch` (`scoreboard_probe.rs:38-46,126`), which comes only from the LCU gameflow session
  (`lcu_client.rs:104-108`). If it is missing, `press()` is always false and no cached placement is replayed. Nothing
  is logged.
- Fix: log once per session when `cache_key` stays `None` in game, so the problem can be diagnosed.

### m6 — CHANGELOG has stale and work-log lines
- `CHANGELOG.md:11` says "neue Bildreferenzen stehen noch aus; keine Formatter gestartet" (new reference pictures
  pending, no formatter run). The snapshots have since been regenerated. The `PF-1:` ticket prefix (:6) and the
  "Prüfung nach Ende der Spiel-/Performancemessung" (check after the game/performance measurement) narrative read as
  a session log.
- Fix: replace them with one gate line that names the checks actually run. Keep the open red-side check as an open
  point.

### m7 — Test hygiene
- `crates/companion-core/tests/scoreboard.rs:89-108` `local_occlusion_regressions` passes without testing anything in
  CI, because `.scratch` is absent there. Either commit the screenshot as a fixture or delete the test.
- The fixtures `crates/companion-core/tests/fixtures/scoreboard/*.png` must go into the same commit as
  `tests/scoreboard.rs`. Otherwise the three fixture tests panic in CI.
- Stray untracked files must not be committed: `old-overlay.json` (1.6 MB), `sb4-test.log`, and
  `crates/companion-app/target/` (4.2 GB, outside the redirected root `target/`). Delete them or add them to
  `.gitignore`.

### m8 — Stale doc comment
- `hold_keys.rs:97`: "An empty list stops polling". This is no longer true in game, because the scoreboard key is
  appended.

## Simplify

### s1 — The old panel's view model is now dead weight
- `companion-core/src/overlay/item_diff/view.rs` still builds titles, labels, portraits, slot views, kills and nine
  i18n strings (`overlay.itemdiff.kills/ally/enemy/trinket/emptySlot/…`). It does this on every model rebuild, only
  so the renderer can read the four fields added in this change (`raw`, `raw_delta`, `known_value`, `complete`).
  `view.rs:1-3` still describes "the item value panel (`#itemdiff`)". Its only remaining consumers are the overlay
  renderer and `tests/overlay_item_diff_view.rs` with its golden.
- Fix: give `item_diff_scoreboard::paint` the `ItemDiffModel` from `compute_priced` directly (rows by index, team
  totals, delta). Delete the view types except `AssetVersions` (wards uses it), its golden and test, and the now
  unused i18n keys. That is several hundred lines.

### s2 — Background step is read but nothing ever writes it
- `app.rs:1298` reads `overlayBackground_v1`. No setting, no i18n key and no writer exist anywhere (DESIGN-1 §B not
  built). So the `"subtle"`/`"full"` branches in `item_diff_scoreboard.rs:346-385` can never run in the product.
- Fix: until §B lands, draw the "none" variant only and remove the pref read and both branches (about 40 lines).

### s3 — `league_sans()` builds a family list for every text draw
- `theme.rs:513-520` calls `fonts.families()` (a fresh `Vec`) once per text and arrow, about 30 times per frame while
  Tab is held. Resolve the family once per paint call and pass it down.

## Checked and fine

- Read-only boundary: only WGC pixels of the game window (D-55 precedent, `borderless=true`), `GetAsyncKeyState` and
  reading `game.cfg`. No input, no memory access, no LCU writes.
- Locks: `valid()` takes `scoreboard` then `hold`. `set_monitored_keys`/`ensure_scoreboard_key` drop the `scoreboard`
  guard before taking `hold`. `poll_once` returns before `on_key`. No lock is held across a capture, a
  thread spawn or a publish. The window-apply mutex is taken only on the pipe ticker thread, never on the UI thread
  that `SetWindowPos` messages, so it cannot deadlock.
- Races: `finish` checks the generation under the lock. `publish` reads the live state, so a late finish after game
  end republishes the cleared state. A reordered publish across keys is rejected by the overlay's size/scale checks.
- WGC: the capture and its D3D device are dropped before `_winrt`; one thread per press, and only until the placement
  is confirmed.
- Coordinates: placement uses physical client px plus the live origin, minus the physical overlay origin, divided by
  `pixels_per_point`. Tests cover a negative monitor origin at 1.25×, a 1920 client, the 6 % row rule and the window
  bounds.
- Number format A.5, `?`/`=`/`≥`, rounding before the range choice, colours and arrow direction per A.3/A.4. The pair
  difference uses unrounded values.
- Gate: item diff needs only master, switch, window shown, key held and not moving. "Always" mode still needs the key.
- Jungle "active until": game time comes from the live client (D-04). The capture is released through the existing
  lifecycle. Old configs load as `None`. en/de/es/ko are complete.
- Seams: `scoreboard-geometry` is additive (README, contract, names.rs and `backend_web.rs` count 19). Persistence key
  `scoreboardGeometry_v1` is new. No migration is touched.

Not checked: fmt/clippy/tests/Playwright (read-only assignment); live red-side placement (M6 of the earlier review,
still open).

## Follow-up FIN-1 (2026-12-09)

Verdict: **APPROVED** (no blocker/major; two minors to note).

|Item|Status|Evidence|
|---|---|---|
|1 Playwright timers steps|resolved|`tests/preview/next/overlay.spec.js:67-73` restores `selectOption("always")` and `.hold-key` `toBeDisabled()`; wrong `toHaveCount(0)` removed|
|2 itemdiff always polled|resolved|`crates/companion-core/src/overlay/panels.rs:69` `Some("always") if panel_id != "itemdiff"`; single source via `HoldDoc::config` (`overlay_cards/hold.rs:46`) used by `scoreboard_probe.rs:144` and the poll set; test `tests/overlay_cards.rs:1029`. `hold_keys.rs:149` only adds `scoreboard_probe::on_key` forwarding — no defect|
|3 game-end publish once|resolved|`scoreboard_probe.rs:97-110` returns when session and geometry are already empty; `on_live` sets a new session on the next game, so the guard re-arms. Test `scoreboard_probe.rs:474`|
|4 dead font family|resolved|no `LeagueSansRegular` left; only `LeagueSans` (used by `item_diff_scoreboard.rs:147,207`), Hangul fallback appended (`theme.rs:736`)|
|6 overlayBackground_v1|left as agreed|—|
|7 occlusion test|resolved|`crates/companion-core/tests/scoreboard.rs:18-24` reads committed fixtures, no `.scratch`. **Minor:** both PNGs are 3.41/3.49 MB, above the ticket's 3 MB cap (6.6 MB repo growth); still untracked — must be added in the commit or the test fails on CI|
|8 jungle active-until coverage|resolved|`overlay.spec.js:309-323` (select, IPC call, storage, back to whole game); manifest selector adds `#jungle-active-until`|
|9 CHANGELOG|resolved|pending-pictures lines gone; downgrade note at `CHANGELOG.md:8`|

kittest.toml (`[linux] threshold = 2.0`): acceptable. 2.0 stays below what layout shifts produce (whole glyph runs), so Linux CI still catches layout/regression changes; only sub-1.5 antialiasing noise is tolerated. **Minor/risk [INFERENCE]:** the ≤1.5 cross-stack bound was measured only for callout/jungler-card pictures; the ~40 scenario pictures now redrawn on Windows have never been compared on Linux — the first `linux-core` run is the proof. If it fails, raise only the affected tests or regenerate those on Linux; do not raise the global threshold further.
