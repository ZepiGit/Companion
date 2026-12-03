# 37 — Merge import silently replaces the local Riot API key
Status: resolved
Severity: low
Kind: contract
Confidence: confirmed (traced)
Slice: BackendPersistence
Type: task

- Location: crates/companion-backend/src/storage.rs:565-635, 798-821
- What: `parse_settings_export` accepts `riotApiKey_v1` and `parsebotApiKey_v1`. `import_entries` protects local secrets only when `replace` is set; the `secrets` vector is empty on merge. The comment says "The local key also wins when an import payload carries its own copy", but that holds only for replace. Merge is the default mode in the UI (`settings/backup.rs:116-120`).
- Trigger: A user imports a shared `lolcompanion-settings-*.json` that someone added a key to. Their own key is overwritten with no message.
- Fix sketch: Keep the local secrets in merge mode too, or drop `SECRET_STORAGE_KEYS` in `parse_settings_export`.

## Comments

- 2026-12-03 — fixed: Import keeps local secrets in merge and replace mode.
