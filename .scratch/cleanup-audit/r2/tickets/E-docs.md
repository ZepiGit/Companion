# Ticket E-docs

## Owned paths
- `README.md`, `docs/**` (not `docs/archive/**`, `docs/handoffs/**`, `docs/HISTORY.md`, `docs/research/**`), `native-overlay/README.md`

## Context
LoL Companion. Four decided changes landed in the code; the living documentation must say what is true now. Verify each
statement against the code before you write it. Language of each document stays as it is (German where it is German).
No builds, no git command that writes; you may run `node scripts/mapping-check.mjs` (read-only). Do not spawn other agents.

## Items
1. **Native-renderer bridge is opt-in.** `crates/companion-backend/src/startup.rs` starts the bridge only when the environment
   variable `COMPANION_NATIVE_BRIDGE` is exactly `1` (read `native_bridge_enabled` and the module doc of
   `native_overlay_bridge.rs`). Update: the README paragraph about `COMPANION_OVERLAY` (add the new variable next to it), the
   README command table row of `publish_native_overlay_minimap`, the README sections about the native/DirectX overlay that say
   or imply the bridge runs on every start, and `native-overlay/README.md` (data channel section: the app must be started with
   the variable). See `.scratch/cleanup-audit/r2/reports/D-bridge.md`, "Needs the orchestrator", for the line references.
2. **Champion trends need a champion id.** `fetch_champion_trends` without `championId` now answers an error; the OP.GG page
   scrape is gone (`.scratch/cleanup-audit/r2/reports/D-trends.md`). Correct any README/docs sentence that describes an HTML
   fallback or an optional `championId` (search `trends`, `championId`, `op.gg` in README and docs).
3. **Boots.** If README/docs describe the Blitz boots detection or its id list, correct it: one shared list in
   `mobalytics_direct.rs`, Blitz excludes the ids the bundled item data cannot prove (`.scratch/cleanup-audit/r2/reports/D-boots.md`).
4. **Rounding.** If a doc names the per-module `js_round` copies, point it at `companion_core::js_value::js_round`.
5. `docs/mapping/*.md`: remove stale `:NNN` line anchors in test references the same way `docs/APP_TESTS.md` was cleaned
   (report A-docs-01, Cross #54: keep `file.rs::test_name`, drop the line number). Then `node scripts/mapping-check.mjs` must report
   0 problems.
6. README: the link `T4.1-Integrationsmatrix` (report A-docs-02, Cross): remove it or mark it as historical if its target no
   longer exists.
7. The two rows in `.scratch/cleanup-audit/r2/cross/docs.md`.

## Output
`.scratch/cleanup-audit/r2/reports/E-docs.md`: per item what you changed (file, old sentence → new sentence) or why nothing
needed to change, and the result of `mapping-check`.
