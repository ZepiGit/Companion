# 12 — Mobalytics reports the rank in its own format, not the app's
Status: resolved
Severity: medium
Kind: contract
Confidence: confirmed (traced)
Slice: BackendProviders
Type: task

- Location: `mobalytics_direct.rs:665-704`, `:218-227`, `:363`, `:767`; consumed at `recommendations/normalize.rs:162-178`, `recommendations/resolver.rs:85-86, 211-216`, `recommendations/tier_list.rs:122-130`
- What: Every other adapter reports `tier_actual` in the app's own rank names (opgg and lolalytics strip `_plus`, deeplol uses `deeplol_actual_tier`, blitz uses `"all"`). Mobalytics passes the raw query value from `moba_rank(tier)` ("EmeraldPlus", "All", "DiamondPlus", "GrandMaster"). `source_context` copies it into `context.tier`, so `context.tier` never equals `requested.tier` ("emerald"). As a result:
  - `candidate_score` never gives Mobalytics its exact-tier point, so it loses ties it should win.
  - `auto_cached` treats every Mobalytics result as degraded (`context.tier != requestedContext.tier`). The resolved recommendation and tier list are rebuilt every 300 s instead of being kept for an hour.
  - SR donor fill (`same_population`) never pairs Mobalytics with a same-rank donor.
  - The UI rank label (`rec_model/head.rs` `rank_label`) finds no match and shows the raw "EmeraldPlus".
  - The Mobalytics-specific default-tier branch in `source_context` (`normalize.rs:154-158`) can never run, because the metadata field is always present.
- Trigger: op.gg and lolalytics fail or are incomplete, so Mobalytics is picked for an SR build or tier list (e.g. requested tier emerald).
- Fix sketch: Report the app's rank name (emerald, all, diamond…) as `tier_actual` and keep the Mobalytics enum in a separate `providerTier` field, the way lolalytics does.

## Comments

- 2026-12-03 — fixed: Mobalytics tier_actual in app rank names, provider enum as providerTier. Test metadata_names_the_queried_rank_in_the_apps_own_rank_names.
