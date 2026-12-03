# 32 — Collection metadata caches deep-clone multi-MB JSON on every call
Status: resolved
Severity: low
Kind: perf
Confidence: confirmed (traced)
Slice: BackendCore
Type: task

- Location: `crates/companion-backend/src/game_watcher.rs:1294`, `:1321` (`skin_meta`, `cdragon_meta`); `:1315`, `:1337`
- What: `if let Some(v) = cache.lock_recover().clone()` deep-clones the cached `Value`. That is about 2 MB for skins, plus roughly 100/500/600 KB for wards, icons and emotes, so about 3 MB of JSON tree is copied on each `get_collection` call. A cold miss also stores one more full clone (`Some(fetched.clone())`). Callers only read the values.
- Trigger: each time the Collection view opens or refreshes; that is tens of thousands of small allocations while holding the cache mutex.
- Fix sketch: store `Arc<Value>` in the cache and return `Arc<Value>`.

## Comments

- 2026-12-03 — fixed: Collection meta caches store Arc<Value>.
