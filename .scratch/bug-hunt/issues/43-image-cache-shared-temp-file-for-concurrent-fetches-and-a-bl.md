# 43 — Image cache: shared temp file for concurrent fetches, and a blocking directory scan after every download
Status: resolved
Severity: low
Kind: concurrency / perf
Confidence: likely
Slice: BackendProviders
Type: task

- Location: `image_cache.rs:44-55, 66-89`
- What: Two concurrent `get` calls for the same URL write the same `<sha>.tmp` and both `rename` it. The loser's rename fails with ENOENT, so `get_image` returns an error even though the download succeeded. Separately, every cache miss runs `prune_image_cache`, a synchronous `read_dir` plus a metadata read on up to ~512 files, on the async worker. The overlay serializes its own requests, so the race needs two callers (the app's `get_image` and the overlay).
- Trigger: the app and the overlay ask for the same uncached icon at the same time; any burst of misses.
- Fix sketch: Use a unique temp name (pid plus counter) and treat a lost rename as success if the target exists; run prune occasionally (every N writes) inside `spawn_blocking`.

## Comments

- 2026-12-03 — fixed: Unique temp names, lost rename counts as success, prune every 32nd store off the async worker.
