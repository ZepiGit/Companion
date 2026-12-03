# 54 — On Windows CI the boundaries "no include from tools/" check only covers `tools/preview` and `tools/standalone`
Status: resolved
Severity: low
Kind: bug (a gate that passes without checking)
Confidence: confirmed (traced)
Slice: JsTooling
Type: task

- Location: tests/preview/boundaries.spec.js:51-63
- What: `const tools = resolve(repo, "tools") + "/"`. On Windows, `resolve()` returns backslash paths, so `included.startsWith(tools)` is never true. Only the fallback regex `tools\/(?:preview|standalone)\/` on the literal include string still applies. `npm test` runs only in the Windows CI job.
- Trigger: A crate adds `include_str!("../../../tools/augment-probe/fixtures.json")`. The test says "tools/ is not" allowed, yet it stays green on CI.
- Fix sketch: Use `resolve(repo, "tools") + path.sep`, or compare `relative(repo, included).split(sep)[0] === "tools"`.

## Comments

- 2026-12-03 — fixed: boundaries check compares the repo-relative first segment, separator-independent.
