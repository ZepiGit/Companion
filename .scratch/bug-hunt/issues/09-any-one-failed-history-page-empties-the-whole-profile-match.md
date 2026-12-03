# 09 — Any one failed history page empties the whole profile match list
Status: resolved
Severity: medium
Kind: bug / contract
Confidence: confirmed (traced)
Slice: BackendCore
Type: task

- Location: `crates/companion-backend/src/game_watcher.rs:254` (`fetch_matches_window`), used at `:290` and `:766`; the comment at `:760-761` says otherwise
- What: `let page = lcu_get(lcu, &path).await?;` returns `None` from the whole function when any page fails, so pages already merged are thrown away. The `fetch_foreign_profile` comment promises "missing pages yield fewer games". `lcu_get` uses `local_client()` with a 2 s total timeout (`local_http.rs:248`). `/lol-match-history/...` is served through Riot's backend, so pages 2–5 can time out or come back 5xx.
- Trigger: the user opens their own or another player's profile. If one of the five 20-game pages times out, the profile shows no matches at all, even though 20–80 games were already fetched.
- Fix sketch: on a failed page, `break` and return `merged` instead of using `?`. A longer timeout for the match-history calls would also help.

## Comments

- 2026-12-03 — fixed: merge_match_pages keeps merged pages when a later page fails. Test a_failed_history_page.
