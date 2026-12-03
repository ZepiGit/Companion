# 52 — The runtime-replay test waits a fixed 350 ms instead of using the mock's own settle hook
Status: resolved
Severity: low
Kind: bug (flaky)
Confidence: likely
Slice: JsTooling
Type: task

- Location: tests/preview/preview.spec.js:698-731; tools/preview/mock-bootstrap.js:345-370, 374-380
- What: The mock's `listen()` calls `scheduleScenario()`, which returns early while a replay is pending (`scenarioReplayScheduled`). The test sleeps `waitForTimeout(350)` after `goto`, then subscribes two `status` listeners and expects exactly 2 events each. If the app's own subscriptions (made after mount, possibly after awaited invokes) scheduled a replay that is still in its 250 ms gap, the test's listeners get 1 or 0 events. `previewRuntime.replaySettled()` exists for exactly this case and is used by no test (grep).
- Trigger: A loaded machine (a single worker running wasm) where the app subscribes more than about 100 ms after the load event.
- Fix sketch: Replace the sleep with `await page.evaluate(() => previewRuntime.replaySettled())`.

## Comments

- 2026-12-03 — fixed: Replay test waits on previewRuntime.replaySettled() instead of 350 ms.
