# 28 — `minimap_hud` does a registry lookup and path probes every second in game, and logs a warning every second when game.cfg is not found
Status: resolved
Severity: low-medium
Kind: perf / resource
Confidence: confirmed (traced)
Slice: BackendCore
Type: task

- Location: `crates/companion-backend/src/host.rs:248-260`, called every tick at `live_client.rs:249`; `game_config.rs:187-215`
- What: `parse_game_config` has a 5 s cache, but `find_lol_config_path()` is called first, uncached, on every 1 Hz poll. Each call opens the HKLM registry key, reads it, and checks up to 5 paths with `exists()`. If nothing is found it emits `warn!("League of Legends config file not found…")`. The default filter is `companion_backend::game_config=warn` (`lib.rs:17`), so that line reaches the rolling log file and stdout.
- Trigger: the install is in a location `game_config` does not list and the registry key is missing. `lcu_client` checks drives C–H × 6 subdirectories; `game_config` checks only 5 fixed paths. Every in-game second then writes one warn line (about 1,800 per 30-minute game), and the HUD is always `None`.
- Fix sketch: cache the resolved path (and the "not found" result, with a TTL) in a `OnceLock`/`Mutex`. Reuse the lockfile directory that was already found.

## Comments

- 2026-12-03 — fixed: Config path lookup cached (hit and miss, 30 s TTL), warning only on a new miss.
