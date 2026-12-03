# 13 — The pick advisor loses op.gg matchups whenever the separate `/synergies` request fails
Status: resolved
Severity: medium
Kind: bug / perf
Confidence: confirmed (traced)
Slice: BackendProviders
Type: task

- Location: `recommendations/opgg.rs:559-571, 596-599`; `recommendations/synergies.rs:63-84`; `pick_advisor.rs:226-241, 72-97`
- What: `meta_winrate_vs` only reads `matchups`, `favored` and `counters`, which come from the main `ranked/{slug}/{pos}` response. `opgg_synergies` fetches `/synergies` first and returns early with `res?` if it fails, before it ever fetches the counters. So:
  - Each of the top 10 candidates costs an extra `/synergies` request the advisor never uses.
  - When `/synergies` returns 404 (no duo data for that lane) or is in transport cooldown (4xx means 300 s), the matchup data is thrown away and `meta_wr` stays at a neutral 0.5.
- Trigger: champ select with known enemies, where a candidate's champion/lane has no synergies page or the URL is cooled down.
- Fix sketch: Fetch synergies and counters independently and return whichever succeeded, or give the advisor its own function that only fetches matchups.

## Comments

- 2026-12-03 — fixed: opgg_matchups/lane_matchups from the ranked response; the advisor no longer depends on /synergies.
