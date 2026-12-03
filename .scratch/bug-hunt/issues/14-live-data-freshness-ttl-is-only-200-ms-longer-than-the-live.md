# 14 — Live-data freshness TTL is only 200 ms longer than the live poll's period, so one slow poll wipes the jungle and relic trackers
Status: resolved
Severity: medium
Kind: bug
Confidence: likely (the code path is traced; how often polls are slow in real games is not measured)
Slice: BackendVision
Type: task

- Location: `crates/companion-backend/src/jungle_tracker.rs:19`, `:1348`, `:1403-1413`; `crates/companion-backend/src/relic_tracker.rs:21`, `:298-303`, `:728-729`, `:868`; producer cadence in `crates/companion-backend/src/live_client.rs:328` and `game_watcher.rs:844-850`
- What: Both trackers treat live evidence as stale when it is older than 1200 ms (`LIVE_TTL`, `LIVE_TTL_MS`). The producer is `poll_live_client`. It does all its work and then calls `tokio::time::sleep(live_poll_backoff(0))`, which is a fixed 1 s sleep after the work, not an interval. So the time between two `received` stamps is 1 s plus one full cycle of work. That cycle includes the HTTPS GET of `allgamedata`, the JSON parse, `reassert_and_check`, `minimap_hud()` (reads and parses `game.cfg` from disk on every poll, `host.rs:248-251`), and the synchronous SQLite `read_value` calls in `prepare_live` and relic `on_live`. If that cycle takes 200 ms or more, the evidence expires. What happens next:
  - **Jungle:** within one 166 ms tick, `current()` fails and the loop takes its inactive branch. That branch drops `view`, `detector`, `assets`, the estimator and the observations. It also calls `inner.clear("waiting_game", "Live-Daten sind nicht mehr aktuell")`, which bumps the generation and clears `live`. The next poll read its `jungleTicket` before the clear, so `on_live` rejects it (`:472`). The poll after that is treated as `changed` and starts a new epoch. `start_assets` then runs again, including a network fetch of `versions.json` (not cached) and any uncached CDragon HUD directory listings. The estimator is reseeded from the prior, so the heat map and MIA history are lost.
  - **Relic:** the worker's `stale_reason` returns `stale_live`, and `fail_worker` calls `reset_binding`, which clears all four relic timers, including running 90 s countdowns. `admit` does the same reset by its own `stale` check (`:298-303`).
- Trigger: any poll cycle of 200 ms or more, for example a slow Live Client API response during a teamfight, a slow `game.cfg` read, or SQLite contention. Windows timer granularity (about 15.6 ms) uses part of that margin.
- Fix sketch: drive the poll from a fixed-period `tokio::time::interval` measured from the start of each request, and/or give the TTL real slack, such as 2× the poll period. Also move the per-poll `game.cfg` parse and calibration reads off the hot path.

## Comments

- 2026-12-03 — fixed: Live poll on a fixed period; tracker TTL 2500 ms for jungle and relic. Tests for a late reply.
