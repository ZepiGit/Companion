# 50 — `MetaChain` keeps every meta request that waited for the manifest, forever
Status: resolved
Severity: low
Kind: resource
Confidence: confirmed (traced)
Slice: CoreDomain
Type: task

- Location: `crates/companion-core/src/meta_chain.rs:213`, `:235-245`, `:258-273`; `crates/companion-core/src/catalog_loads.rs:205`, `:213`
- What: `ask_meta` creates an `attempts` entry every time the manifest call has failed or is still running. Such entries end as `Done` or `Joined` and are never removed; only one that starts its own load is taken out. While the manifest stays failed (offline, nothing cached), every meta request adds one entry, from both the app and the overlay. The "nothing is pruned" comment only covers `loads`.
- Trigger: a long session offline, opening champion details or going through champ selects; the map keeps growing for the life of the process. The amount is small per request.
- Fix sketch: once a `Done` result has been read through `outcome`, or once a newer attempt for the same locale resolves, drop the entry. Or don't store an attempt at all in the failed-manifest branch (`catalog_loads.rs:204-211`), since its result is already known there.

## Comments

- 2026-12-03 — fixed: Failed-manifest requests no longer leave attempt records.
