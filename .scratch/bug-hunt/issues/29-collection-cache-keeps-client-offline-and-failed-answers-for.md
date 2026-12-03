# 29 — Collection cache keeps "client offline" and failed answers for the whole session
Status: resolved
Severity: low
Kind: bug
Confidence: confirmed (traced)
Slice: AppPages
Type: task

- Location: crates/companion-app/src/profile/collection_state.rs:186-190 and 227; companion-backend/src/game_watcher.rs:1645-1647 and 1657-1663
- What: `begin_page` serves any cached `Answer` without asking again, and `finish` caches every answer, `Failed` and `NoData` included. With no LCU connection the backend's `get_collection` returns `json!({})`, which caches as empty or no data under the account's key. Nothing clears `cache`: there is no hook on LCU connect, `summoner` or disconnect.
- Trigger: start the app with the client closed, open Profile (the stored snapshot shows the own puuid) and click Collection. It shows "empty". Start the League client and reopen Collection: still "empty" until the app restarts. Inherited from the old `collectionCache` Map.
- Fix sketch: cache only `Answer::Data` with a non-empty collection, or clear `cache` on LCU connect or `summoner`.

## Comments

- 2026-12-03 — fixed: Collection cache cleared on client connect; pre-connect answers are not cached.
