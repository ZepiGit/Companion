# 44 — The `version` argument of static-data loads is used as a path without validation
Status: resolved
Severity: low
Kind: security (path traversal; the caller is the app's own trusted in-process UI)
Confidence: confirmed (traced)
Slice: BackendProviders
Type: task

- Location: `static_data.rs:500-508` (the `LoadPatch` path skips `is_patch` for `version`; only `fallback` is checked), `:861`, `:1056`, `:1337-1345`; argument parsed in `command_args.rs:295`
- What: `cache_root(cache_dir).join(version).join(locale)` is built from the IPC `version` string. `read_json` reads `<…>/<version>/<locale>/item.json` (or `championFull.json`, etc.) before any network request, so `version = "../../x"` reads and returns a JSON file outside the cache directory. The manifest path validates with `is_patch`; the named-patch path does not.
- Trigger: a `get_item_db` or `get_static_meta` call with a crafted `version`.
- Fix sketch: In `plan_of`, reject a `patch.version` that fails `is_patch`, the same check the fallback already gets.

## Comments

- 2026-12-03 — fixed: plan_of rejects a named patch that is no patch number before any read or request.
