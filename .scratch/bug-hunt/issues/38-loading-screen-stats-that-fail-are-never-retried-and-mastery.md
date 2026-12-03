# 38 — Loading-screen stats that fail are never retried, and mastery requests use summoner id 0
Status: resolved
Severity: low
Kind: bug
Confidence: likely
Slice: BackendPersistence
Type: task

- Location: crates/companion-backend/src/loadscreen_manager.rs:1051, 1100-1116, 1206-1231
- What: `enrich_roster` adds `(connection_revision, key)` to `done` after `publish_player_stats` returns, whether or not anything was published. If the summoner or ranked requests return `None` (timeout or 5xx), that player gets no rank, mastery or history for the rest of the loading screen unless the LCU connection is rebound. `roster_rows` never writes `summonerId` into a row, so `player["summonerId"]` is always absent. When the summoner lookup fails, `summoner` stays 0 and two pointless requests go out: `/lol-champion-mastery/v1/0/...` and `/lol-collections/v1/inventories/0/...`.
- Trigger: One transient LCU failure during the loading screen leaves that player's row without stats until the game starts.
- Fix sketch: Have `stream_player_stats` report success, and mark a player done only if at least the summoner or ranked call succeeded. Skip the mastery requests when `summoner == 0`.

## Comments

- 2026-12-03 — fixed: Loadscreen stats retried for failed players (3 passes); no summoner-0 requests.
