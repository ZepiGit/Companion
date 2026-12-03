# 08 — Queue-mode refetch is thrown away because it runs before `current_lcu` is set
Status: resolved
Severity: medium
Kind: bug
Confidence: confirmed (traced) for the reconnect path, likely for the cold-start path
Slice: BackendCore
Type: task

- Location: `crates/companion-backend/src/lcu_client.rs:446-456`, `:497`, `:575-581`, `:943-950`; `lcu_client.rs:369` clears it on every disconnect
- What: `fetch_queue_mode` drops its reply unless `state.current_lcu` equals the `lcu` it was given (`transport_current`, `:943-950`). `run_lcu` sets `current_lcu = Some(lcu)` only after the WebSocket handshake (`:497`). It starts queue fetches before that point:
  1. In the `reconnecting_to_draft` branch it does `fetch_queue_mode(...).await` (`:455`). The previous disconnect set `current_lcu` to `None` (`:369`), so this call can never pass the check. Its comment says it is there to stop "showing Arena as SR for good", but it never has an effect.
  2. When the app first connects while the client is already in ChampSelect, the previous phase is `""`. `handle_phase` then calls `begin_queue_session` and spawns `fetch_queue_mode` (`:581`) before the handshake. That task makes one loopback GET. `run_lcu` still has to do the region-locale GET and the TLS WebSocket handshake. The fetch usually finishes first and is dropped.
- Trigger: the app starts, or the WebSocket reconnects, while the user is in champ select. Nothing else fetches `/lol-gameflow/v1/session` during ChampSelect (the loadscreen path only does so in Running/Reconnect). The mode stays empty, so the draft payload shows `mode: "UNKNOWN"` with null queueId/mapId for the whole draft. On reconnect this only matters if the original fetch had already failed, which is the case the retry was meant for.
- Fix sketch: set `current_lcu` (or pass an explicit transport token) before the first REST-driven `fetch_queue_mode`. Or run the reconnect fetch, and the cold ChampSelect fetch, after line 497.

## Comments

- 2026-12-03 — fixed: Queue-mode fetch only after current_lcu is set; reconnect replay fetches before champ-select replay.
