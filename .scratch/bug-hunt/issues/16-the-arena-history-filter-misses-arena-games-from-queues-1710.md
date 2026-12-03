# 16 — The Arena history filter misses Arena games from queues 1710 and 1740
Status: resolved
Severity: medium
Kind: bug
Confidence: confirmed (traced)
Slice: CoreDomain
Type: task

- Location: `crates/companion-core/src/profile_history/source.rs:22-28` and `:51`; the queue is sent as-is from `companion-app/src/profile/history/state.rs:507`; `companion-backend/src/match_history.rs:1026` matches it exactly (`queue_id = ?2`).
- What: `HISTORY_FILTERS` has `(Some(1700), "queue.arena")`. The stored path filters on `queue_id = 1700` in SQL, and the live fallback uses `row.queue_id.get() == queue_id`. The rest of the code treats 1700, 1710 and 1740 all as Arena (`context.rs:80`, `profile.rs:776`, the backend `match_history.rs:1132/1218`). Riot's `queues.json` lists 1710 as "Arena" with no deprecation note.
- Trigger: a user who plays the current Arena queue (1710) picks "Arena" in the history filter and gets an empty or nearly empty list, plus recap and chart. The same games do show under "All".
- Fix sketch: let a filter cover a set of queues (Arena = 1700, 1710, 1740) and send that set to `get_match_history` (`queue_id IN (…)`), or filter on the derived mode instead of the queue id.

## Comments

- 2026-12-03 — fixed: Arena filter expands to queues 1700/1710/1740 in the live fallback and SQL (json_each); command contract unchanged.
