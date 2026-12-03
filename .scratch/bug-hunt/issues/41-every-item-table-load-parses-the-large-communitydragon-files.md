# 41 — Every item table load parses the large CommunityDragon files from disk twice, blocking an async worker
Status: resolved
Severity: low
Kind: perf
Confidence: confirmed (traced)
Slice: BackendProviders
Type: task

- Location: `static_data.rs:965-966, 980-986, 1045-1046`, called from `load_items` (`:874`)
- What: `evidence()` parses `items-plugin.json` and `items-catalog.json` from disk (`read_cached`, `:965-966`). It then parses each one again (`:982`) only to check whether the file exists, and `evidence_doc` clones both. The catalog (`items.cdtb.bin.json`) is several MB. All of this is synchronous file I/O and JSON parsing inside an async function on a tokio worker.
- Trigger: every `get_item_db` call: startup, locale switch, and the evidence recheck the app schedules (every 60 s while evidence is incomplete).
- Fix sketch: Use `path.exists()` or remember that the part came from disk; move the file reads to `spawn_blocking`.

## Comments

- 2026-12-03 — fixed: Static-data evidence reads each file once on spawn_blocking; no multi-MB clones.
