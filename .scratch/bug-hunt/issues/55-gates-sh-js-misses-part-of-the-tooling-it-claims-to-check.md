# 55 — `gates.sh js` misses part of the tooling it claims to check
Status: resolved
Severity: low
Kind: contract (CI gap)
Confidence: confirmed (traced)
Slice: JsTooling
Type: task

- Location: scripts/gates.sh:38-45; CLAUDE.md:77
- What: The glob list leaves out `tools/standalone/*.js`, `tools/locale/*.mjs` and `.design-sync/verify-grid.mjs`. It also includes `vite.config.mjs`, which does not exist and is skipped by `[ -e ] || continue`. `backend.js` is indirectly parsed by runtime-contract. `asset-shim.js` and the locale exporter have no syntax gate at all.
- Trigger: A syntax error in `tools/standalone/asset-shim.js` only shows up as a broken standalone page.
- Fix sketch: Add `tools/standalone/*.js tools/locale/*.mjs .design-sync/*.mjs` and drop the dead entry.

## Comments

- 2026-12-03 — fixed: gates.sh js checks whole folders by extension.
