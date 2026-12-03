# 40 — Match history sync can stay in full 10-page mode forever after the v4 migration
Status: resolved
Severity: low
Kind: perf
Confidence: likely (depends on which old games the client still serves)
Slice: BackendProviders
Type: task

- Location: `match_history.rs:807-819, 903, 928-930`; `storage.rs:145`
- What: `deep = count == 0 || needs_damage_backfill(...)`. The check is true while any row has `total_damage_to_champions IS NULL`. Migration v4 only adds the column, so old rows start NULL. Sync fetches pages 0..10 (200 games). Older stored games can only be filled through the detail backfill, and the code itself says old details can stay unavailable (a `Permanent` miss gets a 24 h cooldown, retried after restart). Those rows stay NULL, so every sync (connect, end of game, sync button) fetches all 10 LCU pages and upserts 200 games, and the "stop when a page adds nothing new" exit (`!deep && fresh == 0`) never fires.
- Trigger: an account that synced more than about 200 games before v4, or whose old game details the LCU no longer serves.
- Fix sketch: Limit the damage check to the newest 200 rows (the window sync can actually reach), or record that the backfill ran.

## Comments

- 2026-12-03 — fixed: Damage backfill check limited to the newest 200 rows.
