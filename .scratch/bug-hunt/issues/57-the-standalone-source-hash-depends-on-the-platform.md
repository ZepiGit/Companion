# 57 — The standalone source hash depends on the platform
Status: resolved
Severity: low
Kind: bug
Confidence: confirmed (traced)
Slice: JsTooling
Type: task

- Location: scripts/build-standalone.mjs:63-74, 97-104
- What: `hash.update(relative(repo, path))` hashes OS-specific separators (`dist-next\index.html` vs `dist-next/index.html`). The paths are sorted by plain string order, and there is no length or separator delimiter between path and bytes.
- Trigger: The same checkout is used from WSL and Windows (Michel's setup). `npm run standalone:check` reports "stale" for an identical build, which goes against CLAUDE.md:59 ("--check: deterministisch").
- Fix sketch: Hash `relative(...).split(sep).join("/")` and add a NUL or length prefix between fields.

## Comments

- 2026-12-03 — fixed: Standalone hash uses forward-slash paths and length separators.
