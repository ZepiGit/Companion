# 21 — The manifest-registration drift check cannot see single-quoted or template titles; 15 tests are silently left out of the gate
Status: resolved
Severity: medium
Kind: bug (a gate that passes without checking)
Confidence: confirmed (traced)
Slice: JsTooling
Type: task

- Location: tests/preview/next-parity.spec.js:221-223; tests/preview/next-parity.json (`profile-repair.spec.js`, `preview.spec.js`, `overlay-control.spec.js`)
- What: "every static test title is registered or explicitly omitted" only scans ``/\s*test\(\s*"…"/``, i.e. double-quoted titles. The comment says other titles are "covered by the scenario-set comparison instead", but no such comparison exists anywhere in `tests/` or `scripts/` (grep). These title-list files have tests that are neither registered nor in `omitted`:
  - `profile-repair.spec.js:46`: 8 tests, `` `profile values and focus stay inside cards at …` ``
  - `profile-repair.spec.js:173`: 2 tests, `` `profile history contains wheel and keyboard scrolling at …` ``
  - `preview.spec.js:108`: 2 tests, `` `${button} opens the Overlay settings subtab…` ``
  - `overlay-control.spec.js:9, 57, 93`: 3 single-quoted tests
  
  `titleRegExp` filters all of them out, and nothing reports it.
- Trigger: Anyone adds or renames a test in a title-list file using a template literal or single quotes. It never runs in `npm run test:next`, and the drift check stays green.
- Fix sketch: Get the real titles from `npx playwright test --list --reporter=json`, or at least match all three quote styles and flag any unmatched `test(` call in a title-list file. Add explicit `omitted` entries with reasons for the 15 tests.

## Comments

- 2026-12-03 — fixed: Drift check uses playwright --list titles; 2 tests registered, 13 omitted with reasons.
