# 33 — `Retry-After` with a huge numeric value panics
Status: resolved
Severity: low
Kind: bug
Confidence: confirmed (traced)
Slice: BackendCore
Type: task

- Location: `crates/companion-backend/src/fetch.rs:122-127`
- What: `Duration::from_secs_f64(seconds.max(0.0))` panics when the value is finite but larger than `u64::MAX` seconds (for example `Retry-After: 1e20`). The `is_finite()` guard does not catch that, and it runs before the `MAX_RETRY_WAIT` check.
- Trigger: a 429 or 503 from Data Dragon or CDragon carrying a junk `Retry-After` header. The invoke task for `GetItemDb`/`GetStaticMeta`/`GetImage` then panics.
- Fix sketch: use `Duration::try_from_secs_f64(...)` and fall back to the 1 s default on error.

## Comments

- 2026-12-03 — fixed: Retry-After via try_from_secs_f64 with a 365-day cap; no panic.
