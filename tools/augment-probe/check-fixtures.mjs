import { readFileSync } from 'node:fs';
import { resolve, join } from 'node:path';
import { spawnSync } from 'node:child_process';
import assert from 'node:assert/strict';

const [root, catalog, executable, list] = process.argv.slice(2);
if (!root || !catalog || !executable) throw new Error('Usage: node tools/augment-probe/check-fixtures.mjs <screenshot-root> <catalog.json> <augment_probe.exe> [fixtures.json]');
const fixtures = JSON.parse(readFileSync(list ? resolve(list) : new URL('./fixtures.json', import.meta.url), 'utf8'));
const results = [];
for (const c of fixtures.cases) {
  const mode = c.mode || fixtures.mode;
  assert.ok(mode === 'arena' || mode === 'mayhem', `${c.file}: mode arena|mayhem required`);
  const result = spawnSync(resolve(executable), ['--analyze-file', resolve(catalog), join(resolve(root), c.file), '--mode', mode], { encoding: 'utf8', timeout: 15000, maxBuffer: 1024 * 1024 });
  assert.equal(result.status, 0, `${c.file}: ${result.error?.message || result.stderr}`);
  const observation = JSON.parse(result.stdout);
  assert.equal(observation.kind, 'offline_fixture_probe');
  assert.equal(observation.selectionState, 'unverified');
  assert.equal(observation.candidateFrameCount, c.expectedFrames, c.file);
  if (c.expectedBlocked) assert.equal(observation.blockedDialog, true, c.file);
  assert.equal(observation.cards.length, c.expectedNames.length, c.file);
  c.expectedNames.forEach((name, i) => {
    const options = observation.cards[i].nameEvidence.flatMap(e => e.candidateIdentities.map(c => c.name.toLowerCase()));
    assert.equal(observation.cards[i].slot, i);
    if (name) assert.ok(options.includes(name.toLowerCase()), `${c.file}, slot ${i}: expected ${name}, got ${options}`);
    else assert.equal(options.length, 0, `${c.file}: known OCR miss changed; review and relabel this fixture`);
    if (c.expectedRects) {
      const rect = observation.cards[i].cardRectPx;
      for (const [j, k] of ['x', 'y', 'width', 'height'].entries()) assert.ok(Math.abs(rect[k] - c.expectedRects[i][j]) <= c.allowedPixelError, `${c.file}: ${k}`);
    }
  });
  assert.equal(observation.imagesSaved, false); assert.equal(observation.imagesUploaded, false);
  results.push({ file: c.file, passed: true, cards: observation.candidateFrameCount, namesComplete: observation.threeNamesRecognized, offlineAnalysisMs: observation.elapsedMs, knownMissingName: c.knownMissingName || null });
}
console.log(JSON.stringify({ scope: fixtures.scope, count: results.length, results }, null, 2));
