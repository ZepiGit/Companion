import { expect, test } from "./live-suite.fixture.js";
import { readFile, readdir, stat } from "node:fs/promises";
import { join, relative, sep } from "node:path";

const repoRoot = process.cwd();
const uiRoot = join(repoRoot, "ui");
const previewRoot = join(repoRoot, "tools", "preview");

// Alles, was den Mock-Runtime verraet. Taucht einer dieser Marker unter `ui/`
// auf, kann Tauris Release-Bundle (frontendDist: ../ui) Preview-Code
// mitliefern und im Produktivbetrieb echte Riot-/LCU-Daten ersetzen.
const forbiddenInProduction = [
  "/dev/preview-runtime.js",
  "mock-bootstrap",
  "__LOLCOMPANION_PREVIEW_FIXTURES__",
  "tools/preview",
];

async function filesUnder(directory) {
  const entries = await readdir(directory, { withFileTypes: true });
  const nested = await Promise.all(entries.map(async (entry) => {
    const path = join(directory, entry.name);
    if (entry.isDirectory()) return filesUnder(path);
    return entry.isFile() ? [path] : [];
  }));
  return nested.flat();
}

test("shipped ui/ never references the preview runtime", async () => {
  // ui/tests/ enthaelt node:test-Dateien, die kein HTML-Entrypoint laedt; sie
  // duerfen die Preview-Fixtures fuer Vertragstests importieren.
  const testsRoot = join(uiRoot, "tests") + sep;
  const files = (await filesUnder(uiRoot)).filter((file) => !file.startsWith(testsRoot));
  expect(files.length, "expected ui/ to contain files").toBeGreaterThan(0);

  const offenders = [];
  for (const file of files) {
    if (!/\.(?:js|mjs|html|css|json)$/i.test(file)) continue;
    const content = await readFile(file, "utf8");
    for (const marker of forbiddenInProduction) {
      if (content.includes(marker)) offenders.push(`${relative(repoRoot, file)} -> ${marker}`);
    }
  }

  expect(offenders, offenders.join("\n")).toEqual([]);
});

test("preview assets live outside the release bundle root", async () => {
  const previewRelative = relative(uiRoot, previewRoot);
  expect(
    previewRelative.startsWith(`..${sep}`) || previewRelative.startsWith("../"),
    `tools/preview must not resolve inside ui/ (got ${previewRelative})`,
  ).toBe(true);

  for (const asset of ["mock-bootstrap.js", "fixtures.js", "dev-preview.html"]) {
    const info = await stat(join(previewRoot, asset));
    expect(info.isFile(), `${asset} must exist under tools/preview/`).toBe(true);
  }
});
