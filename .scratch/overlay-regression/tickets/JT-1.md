# JT-1 — Jungle tracker setting "Aktiv bis Minute xx"

## Why
Michel wants to limit the jungle tracker to the early game: after a chosen game minute it should stop completely
(no screen capture, no heat map, no callouts), which also saves work later in the game. Setting text (de):
"Aktiv bis Minute" with a value; en "Active until minute"; es/ko accordingly. A choice "ganzes Spiel" (whole game)
must remain possible and is the default (keeps today's behaviour for existing configs).

## Repo rules
Repo `C:\Users\miche\Desktop\Companion - Kopie`. Read `CLAUDE.md` first (persistence keys stable, new fields
optional/backward compatible; i18n in en/de/es/ko via `crates/companion-core/assets/i18n.json` or the settings text
table used by the neighbouring jungle controls; English why-comments; settings SSR tests render every language and
fail on raw keys; interaction manifest `tests/preview/interaction-manifest.js` counts interactive controls — extend
it, never cut). Do not invent game values (D-04): the cut-off uses the game clock the live client already provides.
Run ONLY these scoped checks when done (toolchain selector mandatory):
`cargo +stable-x86_64-pc-windows-gnu test -p companion-core --test overlay_cards --test overlay_jungler_page`,
`cargo +stable-x86_64-pc-windows-gnu test -p companion-backend --lib jungle_tracker`,
`cd crates/companion-app && cargo +stable-x86_64-pc-windows-gnu test --test overlay_ssr --test overlay_chains`,
`npm test`. No formatter, no other gates, no app launch (a League game is running), no commits.
Another agent is concurrently adding `crates/companion-backend/src/scoreboard_probe.rs` and an IPC event; do not
touch that file, `crates/companion-ipc/src/events.rs` or the README events table.

## Target
- Config model: the jungle tracker config JSON `{ enabled, heatmapEnabled, calloutsEnabled, lostAfterSeconds }`
  (`crates/companion-core/src/overlay/jungler.rs` ~110-140 validation/defaults, `crates/companion-core/src/overlay_cards/jungle.rs` ~31-37)
  gains an optional `activeUntilMinute`: `null`/absent = whole game; otherwise an integer minute, range 5..=60
  (validate like `lostAfterSeconds`: out of range is an error, never silently corrected). Old stored configs
  without the field load unchanged.
- Backend `crates/companion-backend/src/jungle_tracker.rs`: when the live game time (seconds, from the live client
  the tracker already reads) is ≥ `activeUntilMinute*60`, the tracker stops: capture dropped (the existing
  "not wanted" path of the capture lifecycle — immediate drop), no further sightings/heat/callouts, and it publishes
  a status with a distinct reason (e.g. `time_limit`) so the overlay hides the card and the settings/live card can
  say why. Log once: `Jungle-Aufnahmeentscheidung status="time_limit"` style like its neighbours. A new game (or
  raising the limit during the game above the current time) re-enables it.
- Overlay / cards: the jungler panel and heat map render nothing in the `time_limit` state (check
  `crates/companion-overlay/src/app.rs` / `panels/jungler.rs` / `companion-core/src/overlay/jungler_page.rs` for how
  other non-tracking statuses are handled and follow that); the live tab's jungle card
  (`crates/companion-app/src/live/jungle_card.rs`) shows a short status text for it.
- Settings UI: in the jungle tracker card next to "lost after" (`crates/companion-app/src/settings/overlay/` — find
  the file rendering `jungle-lost-after`), a control `id="jungle-active-until"`: a select with "Ganzes Spiel" plus
  minutes 5,8,10,12,14,15,20,25,30 (or a range input with an explicit whole-game option — choose the one matching
  the existing controls' style), writing `activeUntilMinute` through the same write path as the other jungle
  controls. Disabled exactly when the other jungle sub-controls are disabled.
- Tests: core validation (absent → whole game, 5 and 60 accepted, 4/61/non-integer rejected), backend decision as a
  pure function (`tracker_active(game_time_s, until_min) -> bool` style) tested at the boundary, SSR renders the
  control in all four languages, chain test that changing it writes the field, interaction manifest updated.

## Acceptance
- With "bis Minute 15" the tracker captures until 15:00 game time and is fully off afterwards (log line, no capture);
  "Ganzes Spiel" behaves exactly as today.
- Final answer: changed files (one line each), the config JSON with the new field, the status/reason name, test
  output lines of the scoped checks.
