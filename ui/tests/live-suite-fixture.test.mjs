import assert from "node:assert/strict";
import test from "node:test";
import { RuntimeFailureCollector } from "../../tests/preview/live-suite.fixture.js";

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
});

test("runtime failure expectations consume exactly one exact field match", async () => {
  for (const sample of samples) {
    const collector = new RuntimeFailureCollector();
    await collector.expect(sample, async () => collector.record(sample));
    assert.deepEqual(collector.unexpected(), []);
  }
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
