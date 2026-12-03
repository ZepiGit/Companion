# 39 — The Trends tab re-downloads the op.gg page the build view already fetched
Status: resolved
Severity: low
Kind: perf (redundant network I/O)
Confidence: confirmed (traced)
Slice: BackendProviders
Type: task

- Location: `recommendations/trends.rs:525-530` vs `recommendations/opgg.rs:29-53, 529` and `recommendations/resolver.rs:283`
- What: For SR with a champion ID (the app always sends one, see `champs/trends` call args), `fetch_champion_trends` calls `opgg_fetch(slug, POS, opgg_tier(tier), reg)`. That is the exact URL `build_candidate("opgg")` already fetched. The build result even stores the same `opgg_api_trends(v, position)` output under `"trends"`. The two features use different cache keys, so the page is downloaded twice.
- Trigger: open a champion's build, then its Trends subtab (same role, rank and region).
- Fix sketch: Serve trends from the cached build candidate (`{AUTO_EPOCH}:rec:v2:opgg:…` → `["trends"]`) when it is fresh, or cache the raw op.gg response once.

## Comments

- 2026-12-03 — fixed: Trends served from a fresh cached op.gg build of the same population.
