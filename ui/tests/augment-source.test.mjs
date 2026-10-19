import test from 'node:test';
import assert from 'node:assert/strict';
import vm from 'node:vm';
import { readFileSync } from 'node:fs';
import { JSDOM } from 'jsdom';

const source = readFileSync(new URL('../augment-selection.js', import.meta.url), 'utf8');
const main = readFileSync(new URL('../main.js', import.meta.url), 'utf8');
function envelope(extra = {}) {
  return { metadataSchema: 3, source: 'blitz.gg', sourcePopulation: 'champion-mode', mode: 'mayhem',
    modeVariant: null, sourceVariant: null, championId: 103, scope: 'champion-base-only', applicability: 'base-only',
    sourcePatch: '16.20', sourceGeneratedAtUnixSeconds: 900, retrievedAtUnixSeconds: 1000, evaluatedAtUnixSeconds: 1000,
    ttlSeconds: 3600, sourceMaxAgeSeconds: 172800, dataVersion: 'api-fixture-16.20',
    sourceUrl: 'https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem_champion?champion_id=103',
    status: 'available', scale: ['S', 'A', 'B', 'C', 'D'], augments: [{ id: 1038, name: 'From Beginning To End', tier: 'S' }], ...extra };
}
function model() {
  const context = vm.createContext({ window: {} });
  vm.runInContext(source, context);
  const result = context.window.AugmentSelection;
  assert.equal(typeof result.sourceMatches, 'function', 'source population binding is available');
  return result;
}

test('champion-mode basis tiers bind unknown and named live variants without inventing a source variant', () => {
  const binding = model();
  for (const variant of [null, 'bravery', 'custom']) {
    const context = { championId: 103, mode: 'MAYHEM', modeVariant: variant, queueId: 3270, gamePatch: '16.20.1' };
    assert.equal(binding.sourceMatches(envelope(), context, 1000), true);
    assert.equal(binding.tierLabel(envelope().augments[0], envelope(), context, 1000), 'S');
  }
});

test('source binding rejects wrong champion, missing population, patch mismatch and fabricated source variants', () => {
  const binding = model(), context = { championId: 103, mode: 'mayhem', gamePatch: '16.20.1' };
  for (const override of [{ championId: 222 }, { sourcePopulation: null }, { sourcePatch: '16.19' }, { sourcePatch: null },
    { sourceVariant: 'standard' }, { modeVariant: 'standard' }, { metadataSchema: 2 }, { source: 'op.gg' }, { mode: 'arena' }]) {
    assert.equal(binding.sourceMatches(envelope(override), context, 1000), false, JSON.stringify(override));
  }
});

test('source URLs bind the exact mode, population and champion query', () => {
  const binding = model(), context = { championId: 103, mode: 'mayhem', gamePatch: '16.20.1' };
  const base = 'https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/';
  for (const sourceUrl of [base + 'arena_champion?champion_id=103', base + 'aram_mayhem_augments',
    base + 'aram_mayhem_champion?champion_id=222', base + 'aram_mayhem_champion?champion_id=103&extra=1']) {
    assert.equal(binding.sourceMatches(envelope({ sourceUrl }), context, 1000), false, sourceUrl);
  }
});

test('source freshness uses provider generation and retrieval rather than a renewed evaluation clock', () => {
  const binding = model(), context = { championId: 103, mode: 'mayhem' };
  for (const [override, now] of [[{ sourceGeneratedAtUnixSeconds: 1001 }, 1000], [{ retrievedAtUnixSeconds: 1001 }, 1000],
    [{ sourceGeneratedAtUnixSeconds: 0, sourceMaxAgeSeconds: 100 }, 1000], [{ evaluatedAtUnixSeconds: 4700 }, 4700],
    [{ ttlSeconds: 3601 }, 1000], [{ sourceMaxAgeSeconds: 172801 }, 1000]]) {
    assert.equal(binding.sourceMatches(envelope(override), context, now), false);
  }
});

test('pick rate and numeric tier id never replace missing provenance, freshness, population or patch', () => {
  const binding = model(), context = { championId: 103, mode: 'mayhem', gamePatch: '16.20.1' };
  const extras = { tierId: 1, pickRate: 0.09594457988939763 };
  // Zusatzfelder aus T2.7 ändern die Quellenprüfung nicht.
  assert.equal(binding.sourceMatches(envelope(extras), context, 1000), true);
  for (const override of [{ sourcePopulation: null }, { sourcePatch: '16.19' }, { sourcePatch: null }, { championId: 222 },
    { metadataSchema: 2 }, { source: 'op.gg' }, { status: 'stale' }, { ttlSeconds: 0 }, { sourceGeneratedAtUnixSeconds: 1001 },
    { dataVersion: '' }, { sourceUrl: null }]) {
    assert.equal(binding.sourceMatches(envelope({ ...extras, ...override }), context, 1000), false, JSON.stringify(override));
  }
  assert.equal(binding.sourceMatches(envelope(extras), context, 1000 + 3601), false);
  // Die Tier-ID wird nie aus entry.tier abgeleitet und ersetzt kein fehlendes Label.
  const entry = { id: 1038, name: 'From Beginning To End', tier: 'S' };
  assert.equal(binding.tierLabel(entry, envelope(extras), context, 1000), 'S');
  assert.equal('tierId' in entry, false);
  for (const bad of [{ id: 1038, tier: null, tierId: 1 }, { id: 1038, tierId: 2, pickRate: 0.5 }, { id: 1038, tier: 'S+', tierId: 1 }]) {
    assert.equal(binding.tierLabel(bad, envelope(extras), context, 1000), '–', JSON.stringify(bad));
  }
  assert.equal(binding.tierLabel(entry, envelope({ ...extras, sourcePopulation: null }), context, 1000), '–');
});

test('mode fallback is explicitly mode scope and unknown or missing tiers stay unrated', () => {
  const binding = model(), context = { championId: 103, mode: 'arena', queueId: 1740, modeVariant: null };
  const data = envelope({ mode: 'arena', sourcePopulation: 'mode', scope: 'mode', championId: null,
    sourceUrl: 'https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/arena_augments' });
  assert.equal(binding.sourceMatches(data, context, 1000), true);
  assert.equal(binding.sourceMatches({ ...data, sourceUrl: envelope().sourceUrl }, context, 1000), false);
  assert.equal(binding.tierLabel({ id: 48, tier: 'A' }, data, context, 1000), 'A');
  for (const tier of [null, undefined, 6, 'none', 'E', 'S+']) assert.equal(binding.tierLabel({ id: 48, tier }, data, context, 1000), '–');
  assert.equal(binding.tierLabel({ name: 'Unjoined', tier: 'S' }, data, context, 1000), '–');
});

test('the real Live renderer fetches champion basis tiers when the live variant is unknown', async () => {
  const dom = new JSDOM('<section id="live-augments" hidden><div id="live-augments-list"></div></section>', { runScripts: 'outside-only' });
  const win = dom.window, requests = [];
  win.$ = id => win.document.getElementById(id);
  win.eval(readFileSync(new URL('../dom.js', import.meta.url), 'utf8'));
  win.eval(source);
  win.I18N = { t: key => key };
  win.activeMatchContext = { championId: 103, mode: 'MAYHEM', modeVariant: null, gamePatch: '16.20.1', gameId: 42 };
  win.dataContextKey = value => JSON.stringify(value);
  win.liveAugmentSeq = 0;
  win.Date.now = () => 1000_000;
  win.invoke = async (command, args) => { requests.push({ command, args }); return envelope(); };
  try {
    win.eval(main.slice(main.indexOf('function renderLiveAugmentList('), main.indexOf('// Team-Comp-Block des Draft-Boards')));
    win.renderLiveAugments({ id: 103 });
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(requests.length, 1, 'unknown variant must still request the champion-mode population');
    assert.equal(win.document.querySelector('.live-augment-tier')?.textContent, 'S');
    assert.equal(win.document.getElementById('live-augments').hidden, false);
  } finally { win.close(); }
});

test('a late champion source cannot replace the next Live context or its explicit unknown tier', async () => {
  const dom = new JSDOM('<section id="live-augments" hidden><div id="live-augments-list"></div></section>', { runScripts: 'outside-only' });
  const win = dom.window, finish = [];
  win.$ = id => win.document.getElementById(id);
  win.eval(readFileSync(new URL('../dom.js', import.meta.url), 'utf8'));
  win.eval(source);
  win.I18N = { t: key => key };
  win.activeMatchContext = { championId: 103, mode: 'MAYHEM', modeVariant: null, gamePatch: '16.20.1', gameId: 42 };
  win.dataContextKey = value => JSON.stringify(value);
  win.liveAugmentSeq = 0;
  win.Date.now = () => 1000_000;
  win.invoke = () => new Promise(resolve => { finish.push(resolve); });
  try {
    win.eval(main.slice(main.indexOf('function renderLiveAugmentList('), main.indexOf('// Team-Comp-Block des Draft-Boards')));
    win.renderLiveAugments();
    win.activeMatchContext = { ...win.activeMatchContext, championId: 222, gameId: 43 };
    win.renderLiveAugments();
    finish[1](envelope({ championId: 222, sourceUrl: 'https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem_champion?champion_id=222', augments: [{ id: 1038, name: 'Current explicit unknown', tier: null }] }));
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(win.document.querySelector('.live-augment-tier').textContent, '–');
    finish[0](envelope());
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(win.document.querySelector('.live-augment-tier').textContent, '–');
    assert.match(win.document.getElementById('live-augments-list').textContent, /Current explicit unknown/);
    assert.doesNotMatch(win.document.getElementById('live-augments-list').textContent, /From Beginning To End/);
  } finally { win.close(); }
});
