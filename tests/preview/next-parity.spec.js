// scripts/next-parity.cjs stays in use after the cutover —
// playwright.config.js builds the app project family from it and
// scripts/next-test.mjs drives the `next` stage. These cases pin the manifest
// selection (every entry is "all"; anything else is refused instead of being
// read as something it is not) and the hygiene of the interaction manifest.

import assert from "node:assert/strict";
import { describe, it } from "node:test";

import { projectName, selectNextRuns } from "../../scripts/next-parity.cjs";

describe("selectNextRuns", () => {
  it("maps every manifest entry to its file and project", () => {
    const files = selectNextRuns({
      "next/shell.spec.js": "all",
      "versions.spec.js": "all",
    });
    assert.deepEqual(files, ["next/shell.spec.js", "versions.spec.js"]);
    assert.deepEqual(files.map(projectName), ["app:next/shell.spec.js", "app:versions.spec.js"]);
  });

  it("refuses every entry kind other than \"all\"", () => {
    for (const value of ["All", "al", true, null, ["a registered title"]]) {
      assert.throws(() => selectNextRuns({ "versions.spec.js": value }), /must be "all"/, JSON.stringify(value));
    }
  });
});

describe("interaction manifest hygiene", () => {
  it("names only live coverage and never a deleted suite", async () => {
    const { interactionManifest, profileInteractionManifest } = await import("./interaction-manifest.js");
    const entries = [
      ...interactionManifest,
      ...Object.values(profileInteractionManifest).flat(),
    ];
    const keys = new Set();
    for (const entry of entries) {
      assert.match(entry.key, /^[a-z0-9]+(-[a-z0-9]+)*$/, `key ${entry.key}`);
      assert.ok(!keys.has(entry.key), `duplicate manifest key ${entry.key}`);
      keys.add(entry.key);
      // Only two values mean anything after the cutover: a browser test in the
      // app family, or a static/native fact. "node" named suites that no
      // longer exist (ui/tests/ died with the UI).
      assert.ok(
        entry.coverage === "automated" || entry.coverage === "static",
        `${entry.key}: coverage "${entry.coverage}" names a suite that does not exist`,
      );
      const reason = entry.reason ?? "";
      assert.ok(
        !/(ui\/tests|released-interactions|feature-regressions)/.test(reason),
        `${entry.key}: reason names a deleted suite`,
      );
    }
    assert.ok(entries.length >= 60, `the manifest covers the main window (${entries.length} entries)`);
  });
});
