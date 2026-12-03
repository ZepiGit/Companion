# 46 — A failed tier refresh replaces a good tier index with an empty one
Status: resolved
Severity: low
Kind: bug
Confidence: confirmed (traced)
Slice: BackendVision
Type: task

- Location: `crates/companion-backend/src/augment_overlay.rs:812-816` (`unwrap_or(Value::Null)`), `:380` (`current.tiers = Some(Arc::new(tiers))`), `augment_provider.rs:146` (in-flight cap)
- What: `load_sources` maps any provider error to `Null`, so `index_for_patch` builds a `TierIndex` with empty maps. `commit_tiers` installs it unconditionally over the previous good index. After that, `rate()` finds nothing for new cards: new offers and rerolls show no tier until the next refresh, which `TIER_REFRESH_INTERVAL` holds off for 60 s. The provider cache expires every hour (`TTL` / `ttlSeconds = 3600`), so the risky moment is the hourly refetch. The "busy" error from `MAX_INFLIGHT = 2` is another way in.
- Trigger: a network blip or a provider 5xx during the hourly refetch in a long Arena or Mayhem session.
- Fix sketch: keep the previous `tiers` when either source came back `Null`, or merge per scope; only replace the index on an accepted envelope.

## Comments

- 2026-12-03 — fixed: Per-scope tier update; a failed refresh keeps the previous ratings.
