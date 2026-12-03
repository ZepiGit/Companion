# 58 — Mount-gate responses leak in the dev/test server
Status: resolved
Severity: low
Kind: resource
Confidence: likely
Slice: JsTooling
Type: task

- Location: vite.next.config.mjs:50-60
- What: `mountGates.set(gate, response)` is only removed by `/dev/mount-ready`. There is no `response.on("close")` cleanup.
- Trigger: A long `npm run dev` session. Every reload that navigates away before mounting, and every boot that panics during a rebuild (dist-next is briefly removed by `next-build.mjs` `rmSync`), leaves a dead response in the Map forever.
- Fix sketch: `response.on("close", () => mountGates.delete(gate))`.

## Comments

- 2026-12-03 — fixed: Mount gate freed on connection close.
