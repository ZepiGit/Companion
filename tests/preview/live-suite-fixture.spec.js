// Ticket 78, gaps 13–15: the preview runtime fixture
// (tests/preview/live-suite.fixture.js) is Playwright test infrastructure that
// survives the cutover unchanged, but its node unit tests died with ui/tests/.
// These cases pin the collector's contract without a browser: every unconsumed
// failure stays listed, an expectation consumes exactly one exact field match
// produced by its action, and a missing or ambiguous match is rejected instead
// of guessed. A broken collector would either swallow real runtime failures
// (a silent green suite) or reject them (a flaky one).

import assert from "node:assert/strict";
import test from "node:test";

import { RuntimeFailureCollector } from "./live-suite.fixture.js";

const samples = [
  { type: "console.error", message: "boom", url: "http://preview/" },
  { type: "pageerror", message: "uncaught", url: "http://preview/" },
  { type: "http", status: 404, method: "GET", resourceType: "document", url: "http://preview/missing" },
  { type: "requestfailed", message: "net::ERR_ABORTED", method: "GET", resourceType: "script", url: "http://preview/app.js" },
];

test("runtime failure collector keeps every unconsumed failure", () => {
  for (const sample of samples) {
    const collector = new RuntimeFailureCollector();
    collector.record(sample);
    assert.deepEqual(collector.unexpected(), [{ ...sample, expected: false }]);
  }
  // Failures accumulate: all of them stay listed until an expectation
  // consumes them, and assertComplete refuses to sign off on any remainder.
  const collector = new RuntimeFailureCollector();
  for (const sample of samples) collector.record(sample);
  assert.deepEqual(
    collector.unexpected(),
    samples.map((sample) => ({ ...sample, expected: false })),
  );
  assert.throws(() => collector.assertComplete(), /boom/);
});

test("runtime failure expectations consume exactly one exact field match", async () => {
  for (const sample of samples) {
    const collector = new RuntimeFailureCollector();
    const result = await collector.expect(sample, async () => {
      collector.record(sample);
      return "action ran";
    });
    assert.equal(result, "action ran");
    assert.deepEqual(collector.unexpected(), []);
  }
  // Exact field match: among two failures of the same type, only the one
  // matching every recorded field is consumed; the other stays unexpected.
  const collector = new RuntimeFailureCollector();
  await collector.expect({ type: "console.error", message: "two" }, async () => {
    collector.record({ type: "console.error", message: "one", url: "http://preview/" });
    collector.record({ type: "console.error", message: "two", url: "http://preview/" });
  });
  assert.deepEqual(collector.unexpected(), [
    { type: "console.error", message: "one", url: "http://preview/", expected: false },
  ]);
});

test("runtime failure expectations reject missing and ambiguous matches", async () => {
  const missing = new RuntimeFailureCollector();
  await assert.rejects(
    missing.expect({ type: "console.error", message: "expected" }, async () => {
      missing.record({ type: "console.error", message: "different" });
    }),
    /got 0/,
  );

  const ambiguous = new RuntimeFailureCollector();
  await assert.rejects(
    ambiguous.expect({ type: "console.error", message: "duplicate" }, async () => {
      ambiguous.record({ type: "console.error", message: "duplicate" });
      ambiguous.record({ type: "console.error", message: "duplicate" });
    }),
    /got 2/,
  );
});
