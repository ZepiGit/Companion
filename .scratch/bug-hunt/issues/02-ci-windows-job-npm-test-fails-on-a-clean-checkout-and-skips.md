# 02 — CI `windows` job: `npm test` fails on a clean checkout and skips every Rust step after it
Status: resolved
Severity: high
Kind: bug
Confidence: confirmed (traced and reproduced)
Slice: JsTooling
Type: task

- Location: .github/workflows/verify.yml:41-45, tests/preview/live-suite-fixture.spec.js:13, tests/preview/live-suite.fixture.js:1
- What: The workflow comment says the node contracts "need no install: they import node:test/node:fs only". The `windows` job has no `npm ci` and no npm cache, so `node_modules` does not exist. But `npm test` includes `live-suite-fixture.spec.js`. That file imports `./live-suite.fixture.js`, which starts with `import { expect, test as base } from "@playwright/test"`. I copied the two files into a temp dir with no `node_modules` and ran `node --test tests/preview/live-suite-fixture.spec.js`: the file is reported as a failed test and the exit code is 1.
- Trigger: Every push or PR since d60afde. "Node contracts" goes red. "Check formatting", "Lint Rust" and "Test Rust" are default `if: success()` steps, so they are skipped. Only "Check design bundle" (`if: always()`) still runs. The only Windows run of the root-workspace clippy and tests never happens.
- Fix sketch: Add `cache: npm` plus `npm ci` (or `npm ci --ignore-scripts`) before the step. Or move `RuntimeFailureCollector` into a module with no Playwright dependency, so the node contract stays install-free.

## Comments

- 2026-12-03 — fixed: verify.yml windows job: npm cache + npm ci before npm test; the Rust steps no longer depend on the JS steps.
